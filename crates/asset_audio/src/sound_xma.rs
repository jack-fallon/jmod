use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn decode_xma_wave(wave: &[u8], channels: u32, rate: u32) -> Result<Vec<u8>, String> {
    if !(1..=2).contains(&channels)
        || !(8_000..=96_000).contains(&rate)
        || wave.len() > 8 * 1024 * 1024
    {
        return Err("XMA audio dimensions exceed budget".into());
    }
    let limit = u64::from(rate) * u64::from(channels) * 2 * 30;
    let valid = |pcm: &[u8]| {
        !pcm.is_empty() && pcm.len() as u64 <= limit && pcm.len() % (channels as usize * 2) == 0
    };
    let key = format!(
        "{:016x}-{channels}-{rate}-1",
        asset_transport::fnv1a64(wave)
    );
    if let Some(pcm) = asset_transport::cache_get("xma_pcm", &key).filter(|pcm| valid(pcm)) {
        return Ok(pcm);
    }
    let executable = std::env::var_os("IW4L_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let mut child = Command::new(executable)
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-f",
            "wav",
            "-i",
            "pipe:0",
            "-f",
            "s16le",
            "-ac",
            &channels.to_string(),
            "-ar",
            &rate.to_string(),
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("XMA decoder unavailable: {e}"))?;
    let mut input = child.stdin.take().ok_or("XMA decoder input pipe")?;
    let output = child.stdout.take().ok_or("XMA decoder output pipe")?;
    let error = child.stderr.take().ok_or("XMA decoder error pipe")?;
    let wave = wave.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&wave));
    let reader = std::thread::spawn(move || {
        let mut pcm = Vec::new();
        output.take(limit + 1).read_to_end(&mut pcm).map(|_| pcm)
    });
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = error.take(16_384).read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("XMA decoder timed out or could not be reaped".to_owned());
            }
        }
    };
    let wrote = writer.join().map_err(|_| "XMA input worker failed")?;
    let pcm = reader
        .join()
        .map_err(|_| "XMA output worker failed")?
        .map_err(|e| e.to_string())?;
    let error = errors.join().unwrap_or_default();
    let status = status?;
    if !status.success() {
        return Err(format!(
            "XMA decoding failed: {}",
            String::from_utf8_lossy(&error)
        ));
    }
    wrote.map_err(|e| e.to_string())?;
    if !valid(&pcm) {
        return Err("XMA decoded samples exceed budget or are incomplete".into());
    }
    let _ = asset_transport::cache_put("xma_pcm", &key, &pcm);
    Ok(pcm)
}
