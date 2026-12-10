use std::sync::Arc;

use fastfile_nx1::{Ptr, ScriptStrings, StreamError, ZonePtr, ZoneStream};

use crate::{AnimClip, CapturedXAnim, ClipError, ClipNotify, RawXAnimParts, Rotation, Translation};

#[derive(Debug)]
pub enum Nx1AnimationError {
    Stream(StreamError),
    Invalid(&'static str),
    UnsupportedFlags(u8),
    UnsupportedDelta,
    Budget,
    Clip(ClipError),
}

impl From<StreamError> for Nx1AnimationError {
    fn from(error: StreamError) -> Self {
        Self::Stream(error)
    }
}

fn pointer(s: &ZoneStream<'_>, p: Ptr, field: usize) -> Result<Option<Ptr>, Nx1AnimationError> {
    match s.ptr_at(p, field)? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(p) => Ok(Some(s.resolve_alias(p))),
        _ => Err(Nx1AnimationError::Invalid("unloaded animation array")),
    }
}

fn array(
    s: &ZoneStream<'_>,
    p: Ptr,
    field: usize,
    count: usize,
    stride: usize,
) -> Result<Option<Ptr>, Nx1AnimationError> {
    let value = pointer(s, p, field)?;
    match value {
        Some(value) => {
            s.slice_at(
                value,
                0,
                count.checked_mul(stride).ok_or(Nx1AnimationError::Budget)?,
            )?;
        }
        None if count != 0 => return Err(Nx1AnimationError::Invalid("missing animation data")),
        None => {}
    }
    Ok(value)
}

fn script_name(
    s: &ZoneStream<'_>,
    strings: ScriptStrings,
    id: usize,
) -> Result<String, Nx1AnimationError> {
    if id == 0 || id >= strings.count {
        return Err(Nx1AnimationError::Invalid("animation name index"));
    }
    let strings = strings
        .array
        .ok_or(Nx1AnimationError::Invalid("script strings"))?;
    let p =
        pointer(s, strings, id * 4)?.ok_or(Nx1AnimationError::Invalid("animation bone name"))?;
    let name = s.cstr(p)?;
    if name.is_empty() || name.len() > 256 {
        return Err(Nx1AnimationError::Invalid("animation bone name"));
    }
    Ok(name.to_owned())
}

fn valid_rotation(rotation: &Rotation) -> bool {
    let valid = |q: &[f32; 4]| {
        q.iter().all(|v| v.is_finite())
            && (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() <= 0.02
    };
    match rotation {
        Rotation::Default => true,
        Rotation::HalfKeyed(keys) | Rotation::FullKeyed(keys) => keys.values.iter().all(valid),
        Rotation::HalfConstant(q) | Rotation::FullConstant(q) => valid(q),
    }
}

fn valid_translation(translation: &Translation) -> bool {
    let valid = |v: &[f32; 3]| v.iter().all(|v| v.is_finite());
    match translation {
        Translation::Default => true,
        Translation::SmallKeyed(keys) | Translation::FullKeyed(keys) => {
            keys.values.iter().all(valid)
        }
        Translation::Constant(v) => valid(v),
    }
}

fn signed(value: u64, bits: u32) -> f32 {
    let shift = 64 - bits;
    ((value << shift) as i64 >> shift) as f32
}

fn quantized_rotation(q: [f32; 4], negative: bool) -> [u16; 4] {
    let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let scale = if negative { -32767.0 } else { 32767.0 } / length;
    q.map(|v| (v * scale).round() as i16 as u16)
}

fn planar_rotation(word: u16) -> [u16; 4] {
    let mut q = [0.0, 0.0, signed(u64::from(word), 14) / 8191.0, 1.0];
    if word & 0x4000 != 0 {
        q.swap(2, 3);
    }
    quantized_rotation(q, word & 0x8000 != 0)
}

fn packed_rotation(word: u64, wide: bool) -> [u16; 4] {
    let (mut q, index, negative) = if wide {
        (
            [
                signed(word, 15) / 16383.0,
                signed(word >> 15, 15) / 16383.0,
                signed(word >> 30, 15) / 16383.0,
                1.0,
            ],
            (word >> 45) as usize & 3,
            word >> 47 != 0,
        )
    } else {
        (
            [
                signed(word, 9) / 255.0,
                signed(word >> 9, 10) / 511.0,
                signed(word >> 19, 10) / 511.0,
                1.0,
            ],
            (word >> 29) as usize & 3,
            word >> 31 != 0,
        )
    };
    q.rotate_left(index);
    quantized_rotation(q, negative)
}

fn take<'a, T>(
    data: &'a [T],
    cursor: &mut usize,
    count: usize,
) -> Result<&'a [T], Nx1AnimationError> {
    let end = cursor.checked_add(count).ok_or(Nx1AnimationError::Budget)?;
    let result = data
        .get(*cursor..end)
        .ok_or(Nx1AnimationError::Invalid("rotation pool exhausted"))?;
    *cursor = end;
    Ok(result)
}

fn wide_rotation(words: &[u16]) -> [u16; 4] {
    packed_rotation(
        (u64::from(words[0]) << 32) | (u64::from(words[1]) << 16) | u64::from(words[2]),
        true,
    )
}

// The callback must own these arrays before the temporary header is reused.
pub fn capture_nx1_animation(
    s: &ZoneStream<'_>,
    header: Ptr,
    strings: ScriptStrings,
    budget: usize,
) -> Result<CapturedXAnim, Nx1AnimationError> {
    s.slice_at(header, 0, 88)?;
    let mut groups = [0; 12];
    groups.copy_from_slice(s.slice_at(header, 17, 12)?);
    let count = usize::from(groups[11]);
    if count == 0
        || count > 192
        || groups[..7].iter().map(|&n| usize::from(n)).sum::<usize>() != count
        || groups[7..11].iter().map(|&n| usize::from(n)).sum::<usize>() != count
    {
        return Err(Nx1AnimationError::Invalid("animation group counts"));
    }
    let flags = s.u8_at(header, 16)?;
    if flags & !1 != 0 {
        return Err(Nx1AnimationError::UnsupportedFlags(flags));
    }
    if s.ptr_at(header, 84)? != ZonePtr::Null {
        return Err(Nx1AnimationError::UnsupportedDelta);
    }
    let numframes = s.u16_at(header, 14)?;
    let framerate = s.f32_at(header, 40)?;
    if !framerate.is_finite() || framerate <= 0.0 {
        return Err(Nx1AnimationError::Invalid("animation framerate"));
    }
    let name = pointer(s, header, 0)?.ok_or(Nx1AnimationError::Invalid("animation name"))?;
    let name = s.cstr(name)?;
    if name.is_empty() || name.len() > 256 {
        return Err(Nx1AnimationError::Invalid("animation name"));
    }
    let byte_count = usize::from(s.u16_at(header, 4)?);
    let short_count = usize::from(s.u16_at(header, 6)?);
    let int_count = usize::from(s.u16_at(header, 8)?);
    let random_byte_count = usize::from(s.u16_at(header, 10)?);
    let random_int_count = usize::from(s.u16_at(header, 12)?);
    let random_short_count = s.u32_at(header, 32)? as usize;
    let index_count = s.u32_at(header, 36)? as usize;
    let notify_count = usize::from(s.u8_at(header, 29)?);
    let mut cost = count.checked_mul(1024).ok_or(Nx1AnimationError::Budget)?;
    for (n, stride) in [
        (byte_count, 1),
        (short_count, 2),
        (int_count, 4),
        (random_byte_count, 1),
        (random_short_count, 2),
        (random_int_count, 4),
        (index_count, 2),
        (notify_count, 512),
    ] {
        cost = cost
            .checked_add(n.checked_mul(stride * 8).ok_or(Nx1AnimationError::Budget)?)
            .ok_or(Nx1AnimationError::Budget)?;
    }
    if cost > budget {
        return Err(Nx1AnimationError::Budget);
    }
    let read_bytes = |field, n| -> Result<Vec<u8>, Nx1AnimationError> {
        array(s, header, field, n, 1)?
            .map(|p| s.slice_at(p, 0, n).map(<[u8]>::to_vec).map_err(Into::into))
            .unwrap_or(Ok(Vec::new()))
    };
    let read_shorts = |field, n| -> Result<Vec<u16>, Nx1AnimationError> {
        let Some(p) = array(s, header, field, n, 2)? else {
            return Ok(Vec::new());
        };
        (0..n)
            .map(|i| s.u16_at(p, i * 2).map_err(Into::into))
            .collect()
    };
    let read_ints = |field, n| -> Result<Vec<u32>, Nx1AnimationError> {
        let Some(p) = array(s, header, field, n, 4)? else {
            return Ok(Vec::new());
        };
        (0..n)
            .map(|i| s.u32_at(p, i * 4).map_err(Into::into))
            .collect()
    };
    let bone_names = array(s, header, 48, count, 2)?
        .ok_or(Nx1AnimationError::Invalid("animation bone names"))?;
    let names = (0..count)
        .map(|i| script_name(s, strings, usize::from(s.u16_at(bone_names, i * 2)?)))
        .collect::<Result<_, _>>()?;
    let mut notifies = Vec::with_capacity(notify_count);
    if let Some(p) = array(s, header, 80, notify_count, 8)? {
        for i in 0..notify_count {
            let time = s.f32_at(p, i * 8 + 4)?;
            if !time.is_finite() || !(0.0..=1.0).contains(&time) {
                return Err(Nx1AnimationError::Invalid("notify time"));
            }
            notifies.push(ClipNotify {
                name: script_name(s, strings, usize::from(s.u16_at(p, i * 8)?))?,
                time,
            });
        }
    }
    let shorts = read_shorts(56, short_count)?;
    let ints = read_ints(60, int_count)?;
    let random_shorts = read_shorts(64, random_short_count)?;
    let random_ints = read_ints(72, random_int_count)?;
    let mut short_cursor = 0;
    let mut random_short_cursor = 0;
    let mut random_int_cursor = 0;
    let mut native_shorts = Vec::new();
    let mut native_random_shorts = Vec::new();
    for (group, bones) in [(1, groups[1]), (2, groups[2]), (3, groups[3])] {
        for _ in 0..bones {
            let size = take(&shorts, &mut short_cursor, 1)?[0];
            if size > numframes {
                return Err(Nx1AnimationError::Invalid("rotation key count"));
            }
            native_shorts.push(size);
            if numframes >= 256 {
                let indices = if size >= 64 {
                    (usize::from(size) - 1) / 256 + 2
                } else {
                    usize::from(size) + 1
                };
                native_shorts.extend(take(&shorts, &mut short_cursor, indices)?);
            }
            for _ in 0..=size {
                let q = match group {
                    1 => planar_rotation(take(&random_shorts, &mut random_short_cursor, 1)?[0]),
                    2 => packed_rotation(
                        u64::from(take(&random_ints, &mut random_int_cursor, 1)?[0]),
                        false,
                    ),
                    _ => wide_rotation(take(&random_shorts, &mut random_short_cursor, 3)?),
                };
                native_random_shorts.extend(q);
            }
        }
    }
    let mut int_cursor = 0;
    for _ in 0..groups[4] {
        native_shorts.extend(planar_rotation(take(&shorts, &mut short_cursor, 1)?[0]));
    }
    for _ in 0..groups[5] {
        native_shorts.extend(packed_rotation(
            u64::from(take(&ints, &mut int_cursor, 1)?[0]),
            false,
        ));
    }
    for _ in 0..groups[6] {
        native_shorts.extend(wide_rotation(take(&shorts, &mut short_cursor, 3)?));
    }
    native_shorts.extend_from_slice(&shorts[short_cursor..]);
    native_random_shorts.extend_from_slice(&random_shorts[random_short_cursor..]);
    let parts = RawXAnimParts {
        name: name.to_owned(),
        names,
        notifies,
        flags,
        numframes,
        framerate,
        bone_count: [
            groups[0],
            0,
            groups[1] + groups[2] + groups[3],
            0,
            groups[4] + groups[5] + groups[6],
            groups[7],
            groups[8],
            groups[9],
            groups[10],
            groups[11],
        ],
        data_byte: read_bytes(52, byte_count)?,
        data_short: native_shorts,
        data_int: ints[int_cursor..].to_vec(),
        random_data_short: native_random_shorts,
        random_data_byte: read_bytes(68, random_byte_count)?,
        random_data_int: random_ints[random_int_cursor..].to_vec(),
        indices: if numframes < 256 {
            read_bytes(76, index_count)?
                .into_iter()
                .map(u16::from)
                .collect()
        } else {
            read_shorts(76, index_count)?
        },
        delta_trans: None,
    };
    let clip = AnimClip::from_parts(&parts).map_err(Nx1AnimationError::Clip)?;
    if clip
        .tracks
        .iter()
        .any(|track| !valid_rotation(&track.rotation) || !valid_translation(&track.translation))
    {
        return Err(Nx1AnimationError::Invalid("animation key values"));
    }
    Ok(CapturedXAnim {
        namespace: asset_core::AssetNamespace::Nx1,
        parts: Arc::new(parts),
    })
}
