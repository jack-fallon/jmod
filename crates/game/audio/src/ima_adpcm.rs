//! IMA ADPCM (WAVE format 0x11) as CoD Online's loaded sounds store it: the
//! WAV block layout, `block_align` bytes per block. Each block starts with a
//! 4-byte header per channel (first sample as i16, step index, a spare
//! byte), then 4-bit codes, low nibble first, in 4-byte runs per channel.

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const INDEX_STEP: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

struct Channel {
    sample: i32,
    index: i32,
}

impl Channel {
    fn next(&mut self, code: u8) -> i16 {
        let step = STEPS[self.index as usize];
        let mut diff = step >> 3;
        if code & 1 != 0 {
            diff += step >> 2;
        }
        if code & 2 != 0 {
            diff += step >> 1;
        }
        if code & 4 != 0 {
            diff += step;
        }
        self.sample = if code & 8 != 0 {
            self.sample - diff
        } else {
            self.sample + diff
        }
        .clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        self.index = (self.index + INDEX_STEP[usize::from(code & 7)]).clamp(0, 88);
        self.sample as i16
    }
}

/// Decodes `data` to interleaved samples in -1..1, at most `frames` frames
/// (0: every frame the blocks hold). `None` for a layout it cannot be: no
/// whole block header, a block too small for its channels, or 3+ channels.
pub(crate) fn decode(
    data: &[u8],
    block_align: usize,
    channels: usize,
    frames: usize,
) -> Option<Vec<f32>> {
    if !(1..=2).contains(&channels)
        || block_align < 8 * channels
        || block_align % (4 * channels) != 0
    {
        return None;
    }
    let per_block = 1 + (block_align - 4 * channels) * 2 / channels;
    let mut out = Vec::with_capacity(data.len().div_ceil(block_align) * per_block * channels);
    for block in data.chunks(block_align) {
        if block.len() < 4 * channels {
            break;
        }
        let mut state: Vec<Channel> = (0..channels)
            .map(|c| Channel {
                sample: i32::from(i16::from_le_bytes([block[c * 4], block[c * 4 + 1]])),
                index: i32::from(block[c * 4 + 2]).min(88),
            })
            .collect();
        let start = out.len();
        for channel in &state {
            out.push(f32::from(channel.sample as i16) / 32768.0);
        }
        let body = &block[4 * channels..];
        let runs = body.len() / (4 * channels);
        let mut frame = vec![0i16; 8 * channels];
        for run in 0..runs {
            for (c, channel) in state.iter_mut().enumerate() {
                let bytes = &body[(run * channels + c) * 4..][..4];
                for (k, &byte) in bytes.iter().enumerate() {
                    frame[(2 * k) * channels + c] = channel.next(byte & 0x0f);
                    frame[(2 * k + 1) * channels + c] = channel.next(byte >> 4);
                }
            }
            out.extend(frame.iter().map(|&s| f32::from(s) / 32768.0));
        }
        debug_assert!(out.len() - start <= per_block * channels);
    }
    if frames > 0 {
        out.truncate(frames * channels);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn mono_block_holds_header_sample_and_two_per_byte() {
        // Header: sample 1000, index 0; then 4 bytes of zero codes.
        let block = [0xe8, 0x03, 0, 0, 0, 0, 0, 0];
        let out = decode(&block, 8, 1, 0).unwrap();
        assert_eq!(out.len(), 1 + 8);
        assert_eq!(out[0], 1000.0 / 32768.0);
        // Code 0 adds step >> 3 (7 >> 3 = 0) and lowers the index: stays 1000.
        assert!(out.iter().all(|&s| s == 1000.0 / 32768.0));
    }

    #[test]
    fn positive_codes_climb_and_frames_truncate() {
        let block = [0, 0, 0, 0, 0x77, 0x77, 0x77, 0x77];
        let out = decode(&block, 8, 1, 5).unwrap();
        assert_eq!(out.len(), 5);
        assert!(out.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn stereo_interleaves_channels() {
        // Left header 100, right header -100; codes zero.
        let mut block = vec![100, 0, 0, 0, 0x9c, 0xff, 0, 0];
        block.extend_from_slice(&[0; 8]);
        let out = decode(&block, 16, 2, 0).unwrap();
        assert_eq!(out.len(), 2 * 9);
        assert!(out.chunks(2).all(|f| f[0] > 0.0 && f[1] < 0.0));
    }

    #[test]
    fn rejects_bad_layouts() {
        assert!(decode(&[0; 8], 8, 3, 0).is_none());
        assert!(decode(&[0; 8], 6, 1, 0).is_none());
    }
}
