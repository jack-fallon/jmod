//! Prints a zone's sound aliases as the sound catalog reads them: each
//! alias's file (loaded or streamed), volume, distances, flags and falloff curve, and the
//! loaded sounds' formats. `zone_sounds <zone.ff> [max aliases]`.

fn main() {
    let mut args = std::env::args().skip(1);
    let path = std::path::PathBuf::from(args.next().expect("zone_sounds <zone.ff> [max]"));
    let max: usize = args.next().and_then(|v| v.parse().ok()).unwrap_or(40);
    let catalog = match asset_audio::load_sound_catalog(&path) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let (mut loaded, mut streamed, mut none) = (0, 0, 0);
    for sound in &catalog.sounds {
        for alias in &sound.aliases {
            match (&alias.loaded_name, &alias.streamed) {
                (Some(_), _) => loaded += 1,
                (None, Some(_)) => streamed += 1,
                _ => none += 1,
            }
        }
    }
    println!(
        "{} sounds, aliases: {loaded} loaded, {streamed} streamed, {none} without a file; {} loaded sounds",
        catalog.sounds.len(),
        catalog.loaded.len()
    );
    for sound in catalog.sounds.iter().take(max) {
        for alias in sound.aliases.iter().take(1) {
            println!(
                "{:<36} file={:?} streamed={:?} vol={:.2}-{:.2} dist={:.0}-{:.0} flags={:x?} prob={:.2} curve={:?}",
                sound.name,
                alias.loaded_name,
                alias.streamed,
                alias.vol_min,
                alias.vol_max,
                alias.dist_min,
                alias.dist_max,
                alias.flags,
                alias.probability,
                alias
                    .volume_falloff
                    .as_ref()
                    .map(|curve| (&curve.name, &curve.knots))
            );
        }
    }
    if std::env::var_os("ZS_CURVES").is_some() {
        for curve in catalog.curves.values() {
            println!("curve {} {:?}", curve.name, curve.knots);
        }
    }
    let mut shapes = std::collections::BTreeMap::new();
    for pcm in &catalog.loaded {
        let blocks = if pcm.block_size > 0 {
            pcm.encoded_bytes().len().div_ceil(pcm.block_size as usize)
        } else {
            0
        };
        *shapes
            .entry((pcm.format(), pcm.channels(), pcm.bits(), pcm.block_size))
            .or_insert(0usize) += 1;
        if std::env::var_os("ZS_ALL").is_some() {
            println!(
                "loaded {} fmt={} ch={} bits={} rate={} block={} samples={} bytes={} blocks={blocks}",
                pcm.name,
                pcm.format(),
                pcm.channels(),
                pcm.bits(),
                pcm.rate,
                pcm.block_size,
                pcm.samples,
                pcm.encoded_bytes().len()
            );
        }
    }
    for ((format, channels, bits, block), n) in shapes {
        println!("loaded shape format={format} channels={channels} bits={bits} block={block}: {n}");
    }
}
