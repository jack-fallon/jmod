use crate::{Ptr, StreamResult, ZoneStream};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightGridVolumeGeometry {
    pub mins: [u16; 3],
    pub maxs: [u16; 3],
    pub block_mins: [u16; 3],
    pub block_maxs: [u16; 3],
    pub node_version: u16,
    pub leaf_version: u16,
    pub root_count: usize,
    pub roots: Option<Ptr>,
    pub node_count: usize,
    pub nodes: Option<Ptr>,
    pub leaf_bytes: usize,
    pub leaves: Option<Ptr>,
    pub sample_count: usize,
    pub samples: Option<Ptr>,
}

impl LightGridVolumeGeometry {
    pub(crate) fn read(s: &ZoneStream<'_>, p: Ptr) -> StreamResult<Self> {
        let pointer = |field| match s.ptr_at(p, field)? {
            crate::ZonePtr::Null => Ok(None),
            crate::ZonePtr::Offset(pointer) => Ok(Some(pointer)),
            value => Err(crate::StreamError::InvalidPointer {
                table: "light volume",
                value,
            }),
        };
        Ok(Self {
            mins: [s.u16_at(p, 56)?, s.u16_at(p, 58)?, s.u16_at(p, 60)?],
            maxs: [s.u16_at(p, 62)?, s.u16_at(p, 64)?, s.u16_at(p, 66)?],
            block_mins: [s.u16_at(p, 68)?, s.u16_at(p, 70)?, s.u16_at(p, 72)?],
            block_maxs: [s.u16_at(p, 74)?, s.u16_at(p, 76)?, s.u16_at(p, 78)?],
            node_version: s.u16_at(p, 80)?,
            leaf_version: s.u16_at(p, 82)?,
            root_count: s.u32_at(p, 84)? as usize,
            roots: pointer(88)?,
            node_count: s.u32_at(p, 92)? as usize,
            nodes: pointer(96)?,
            leaf_bytes: s.u32_at(p, 100)? as usize,
            leaves: pointer(104)?,
            sample_count: s.u32_at(p, 108)? as usize,
            samples: pointer(112)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VolumeSample {
    pub color: u16,
    pub primary: u8,
    pub sun_visible: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct LightGridVolume<'a> {
    pub geometry: LightGridVolumeGeometry,
    pub roots: &'a [u8],
    pub nodes: &'a [u8],
    pub leaves: &'a [u8],
    pub samples: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeError {
    UnsupportedVersion,
    InvalidBounds,
    Truncated,
    InvalidMask { expected: usize, mask: u8 },
    InvalidReference,
}

type Result<T> = core::result::Result<T, VolumeError>;

impl<'a> LightGridVolume<'a> {
    pub fn from_stream(s: &'a ZoneStream<'_>, g: LightGridVolumeGeometry) -> StreamResult<Self> {
        let table = |p: Option<Ptr>, n: usize, stride: usize| {
            if n == 0 {
                return Ok(&[][..]);
            }
            s.slice_at(
                p.ok_or(crate::StreamError::MissingGeometry)?,
                0,
                n.checked_mul(stride)
                    .ok_or(crate::StreamError::MissingGeometry)?,
            )
        };
        Ok(Self {
            geometry: g,
            roots: table(g.roots, g.root_count, 4)?,
            nodes: table(g.nodes, g.node_count, 4)?,
            leaves: table(g.leaves, g.leaf_bytes, 1)?,
            samples: table(g.samples, g.sample_count, 54)?,
        })
    }

    pub fn validate(&self) -> Result<()> {
        let g = self.geometry;
        if g.node_version > 2 || g.leaf_version > 1 {
            return Err(VolumeError::UnsupportedVersion);
        }
        if (0..3).any(|a| g.mins[a] > g.maxs[a] || g.block_mins[a] > g.block_maxs[a])
            || g.root_count != usize::from(g.block_maxs[2] - g.block_mins[2]) + 1
            || g.sample_count > usize::from(u16::MAX) + 1
        {
            return Err(VolumeError::InvalidBounds);
        }
        for (bytes, count, stride) in [
            (self.roots, g.root_count, 4),
            (self.nodes, g.node_count, 4),
            (self.leaves, g.leaf_bytes, 1),
            (self.samples, g.sample_count, 54),
        ] {
            if count.checked_mul(stride) != Some(bytes.len()) {
                return Err(VolumeError::Truncated);
            }
        }
        Ok(())
    }

    pub fn sample(&self, coords: [u16; 3]) -> Result<Option<VolumeSample>> {
        let g = self.geometry;
        if coords[2] < g.mins[2] || coords[2] > g.maxs[2] {
            return Ok(None);
        }
        let block = coords.map(|v| v >> 1);
        if block[2] < g.block_mins[2] || block[2] > g.block_maxs[2] {
            return Ok(None);
        }
        let root = be32(self.roots, usize::from(block[2] - g.block_mins[2]) * 4)?;
        if root == u32::MAX {
            return Ok(None);
        }
        let base = if g.node_version > 1 { root as usize } else { 0 };
        let mut node = root as usize;
        for depth in 0..6 {
            let at = node.checked_mul(4).ok_or(VolumeError::InvalidReference)?;
            let reference = be16(self.nodes, at)?;
            let mask = be16(self.nodes, at + 2)?;
            if reference & 0x8000 != 0 {
                let (flags, count, offset) = if g.node_version == 0 {
                    (
                        reference & 0xf000,
                        usize::from((reference >> 8) & 15) + 1,
                        (usize::from(reference & 255) << 16) | usize::from(mask),
                    )
                } else {
                    (
                        reference & 0xf800,
                        usize::from((reference >> 7) & 15) + 1,
                        (usize::from(reference & 127) << 16) | usize::from(mask),
                    )
                };
                let output = self.leaf(block, depth, flags, count, offset)?;
                let Some(output) = output else {
                    return Ok(None);
                };
                let corner =
                    usize::from((coords[0] & 1) | ((coords[1] & 1) << 1) | ((coords[2] & 1) << 2));
                let color = output.colors[corner];
                if color == 0 {
                    return Ok(None);
                }
                if usize::from(color) >= g.sample_count {
                    return Err(VolumeError::InvalidReference);
                }
                return Ok(Some(VolumeSample {
                    color,
                    primary: output.primaries[corner],
                    sun_visible: output.sun & (1 << corner) != 0,
                }));
            }
            let shift = [10, 8, 6, 4, 2, 0][depth];
            let child = ((block[1] >> shift) & 3) * 4 + ((block[0] >> shift) & 3);
            if mask & (1 << child) == 0 {
                return Ok(None);
            }
            let before = mask & ((1u32 << child) - 1) as u16;
            node = base
                .checked_add(usize::from(reference))
                .and_then(|v| v.checked_add(before.count_ones() as usize))
                .ok_or(VolumeError::InvalidReference)?;
        }
        Err(VolumeError::InvalidReference)
    }

    fn leaf(
        &self,
        block: [u16; 3],
        depth: usize,
        flags: u16,
        count: usize,
        offset: usize,
    ) -> Result<Option<Block>> {
        let mut reader = Reader::new(self.leaves.get(offset..).ok_or(VolumeError::Truncated)?, offset);
        let sun = if flags & 0x4000 != 0 {
            reader.byte()?
        } else {
            0
        };
        let primary = if flags & 0x2000 != 0 {
            reader.byte()?
        } else {
            0
        };
        let color = if flags & 0x1000 != 0 {
            reader.word()?
        } else {
            0
        };
        let base = if flags & 0x0800 != 0 {
            reader.word()?
        } else {
            0
        };
        if self.geometry.leaf_version != 0 {
            let lights = usize::from(reader.byte()?);
            reader.bytes(lights)?;
        }
        let mut out = Block {
            colors: [color; 8],
            primaries: [primary; 8],
            sun,
        };
        let format = [4, 4, 2, 2, 1, 0][depth];
        let index = if format == 0 {
            usize::from(((block[1] & 3) << 2) | (block[0] & 3))
        } else {
            let key = match format {
                1 => u32::from(((block[1] & 15) << 4) | (block[0] & 15)),
                2 => u32::from(((block[1] & 255) << 8) | (block[0] & 255)),
                _ => (u32::from(block[1]) << 16) | u32::from(block[0]),
            };
            reader.align(format)?;
            let ids = reader.bytes(count * format)?;
            let mut found = None;
            for i in 0..count {
                let value = match format {
                    1 => u32::from(ids[i]),
                    2 => u32::from(be16(ids, i * 2)?),
                    _ => be32(ids, i * 4)?,
                };
                if value == key {
                    found = Some(i);
                    break;
                }
            }
            let Some(index) = found else { return Ok(None) };
            index
        };
        let relative = if format == 0 {
            usize::from(reader.bytes(16)?[index])
        } else if count > 1 {
            let offsets = reader.bytes(count - 1)?;
            if index == 0 {
                0
            } else {
                usize::from(offsets[index - 1])
            }
        } else {
            0
        };
        if relative == 255 {
            return Ok(None);
        }
        reader.align(2)?;
        let start = reader
            .cursor
            .checked_add(relative * 2)
            .ok_or(VolumeError::Truncated)?;
        let mut packed = Reader::new(reader.data.get(start..).ok_or(VolumeError::Truncated)?, offset + start);
        decode_block(&mut packed, base, &mut out)?;
        Ok(Some(out))
    }

    pub fn coefficients(&self, index: u16) -> Result<[[f32; 3]; 9]> {
        if usize::from(index) >= self.geometry.sample_count {
            return Err(VolumeError::InvalidReference);
        }
        let mut out = [[0.0; 3]; 9];
        for (coefficient, rgb) in out.iter_mut().enumerate() {
            for (channel, value) in rgb.iter_mut().enumerate() {
                let word = be16(
                    self.samples,
                    usize::from(index) * 54 + (coefficient * 3 + channel) * 2,
                )?;
                let normalized = f32::from(word) * (1.0 / 65535.0);
                *value = if coefficient == 0 {
                    normalized * 4.0
                } else {
                    normalized * 8.0 - 4.0
                };
            }
        }
        Ok(out)
    }
}

struct Block {
    colors: [u16; 8],
    primaries: [u8; 8],
    sun: u8,
}

struct Reader<'a> {
    data: &'a [u8],
    cursor: usize,
    origin: usize,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8], origin: usize) -> Self {
        Self { data, cursor: 0, origin }
    }
    fn align(&mut self, alignment: usize) -> Result<()> {
        self.cursor = self
            .origin.checked_add(self.cursor).and_then(|v| v.checked_add(alignment - 1))
            .ok_or(VolumeError::Truncated)?
            & !(alignment - 1);
        self.cursor -= self.origin;
        if self.cursor > self.data.len() {
            return Err(VolumeError::Truncated);
        }
        Ok(())
    }
    fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.cursor.checked_add(len).ok_or(VolumeError::Truncated)?;
        let bytes = self
            .data
            .get(self.cursor..end)
            .ok_or(VolumeError::Truncated)?;
        self.cursor = end;
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn aligned_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        self.align(2)?;
        self.bytes(len)
    }
    fn word(&mut self) -> Result<u16> {
        be16(self.aligned_bytes(2)?, 0)
    }
}

fn be16(bytes: &[u8], at: usize) -> Result<u16> {
    let bytes = bytes
        .get(at..at.checked_add(2).ok_or(VolumeError::Truncated)?)
        .ok_or(VolumeError::Truncated)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}
fn be32(bytes: &[u8], at: usize) -> Result<u32> {
    let bytes = bytes
        .get(at..at.checked_add(4).ok_or(VolumeError::Truncated)?)
        .ok_or(VolumeError::Truncated)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn assign<T: Copy>(values: &mut [T; 8], mask: u8, value: T) {
    for (i, out) in values.iter_mut().enumerate() {
        if mask & (1 << i) != 0 {
            *out = value;
        }
    }
}

fn decode_block(reader: &mut Reader<'_>, base: u16, out: &mut Block) -> Result<()> {
    let header = reader.byte()?;
    let primary_count = usize::from((header >> 3) & 3);
    let color_count = usize::from(header & 7);
    if header & 128 != 0 {
        out.sun = reader.byte()?;
    }
    if header & 64 != 0 {
        let masks = reader.bytes(primary_count)?;
        let values = reader.bytes(primary_count)?;
        for (&mask, &value) in masks.iter().zip(values) {
            assign(&mut out.primaries, mask, value);
        }
    } else if primary_count == 0 {
        out.primaries.copy_from_slice(reader.bytes(8)?);
    } else {
        let mut mask = reader.byte()?;
        if mask.count_ones() as usize != primary_count {
            return Err(VolumeError::InvalidMask { expected: primary_count, mask });
        }
        for &value in reader.bytes(primary_count)? {
            let index = mask.trailing_zeros() as usize;
            out.primaries[index] = value;
            mask &= mask - 1;
        }
    }
    let offset_color = |value: u8| -> Result<u16> {
        if value == 255 {
            Ok(0)
        } else {
            base.checked_add(u16::from(value))
                .ok_or(VolumeError::InvalidReference)
        }
    };
    if header & 32 != 0 {
        let masks = reader.bytes(color_count)?;
        for &mask in masks {
            let color = if base == 0 {
                reader.word()?
            } else {
                offset_color(reader.byte()?)?
            };
            assign(&mut out.colors, mask, color);
        }
    } else if color_count == 0 {
        for color in &mut out.colors {
            *color = if base == 0 {
                reader.word()?
            } else {
                offset_color(reader.byte()?)?
            };
        }
    } else if base == 0 && color_count == 7 {
        let local_base = reader.word()?;
        for (out, &value) in out.colors.iter_mut().zip(reader.bytes(8)?) {
            if value != 255 {
                *out = local_base
                    .checked_add(u16::from(value))
                    .ok_or(VolumeError::InvalidReference)?;
            }
        }
    } else {
        let mut mask = reader.byte()?;
        if mask.count_ones() as usize != color_count {
            return Err(VolumeError::InvalidMask { expected: color_count, mask });
        }
        for _ in 0..color_count {
            let index = mask.trailing_zeros() as usize;
            out.colors[index] = if base == 0 {
                reader.word()?
            } else {
                offset_color(reader.byte()?)?
            };
            mask &= mask - 1;
        }
    }
    reader.align(2)
}
