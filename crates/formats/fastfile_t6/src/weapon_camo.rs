//! `WeaponCamo`: how one gun wears each camo.

use alloc::vec::Vec;

use crate::AssetType;
use crate::walk::{LoadedAsset, Ptr, ZoneLoad};

const PATTERN_BASE: u32 = 8;
const SOLID_BASE: u32 = 4;
const SETS: u32 = 12;
const SET_COUNT: usize = 16;
const SET_SIZE: u32 = 20;
const MATERIAL_SETS: u32 = 20;
const MATERIAL_SET_COUNT: usize = 24;
const MATERIAL_SET_SIZE: u32 = 8;
const MATERIAL_SIZE: u32 = 44;

/// One camo's images on a gun: `pattern` goes over its body, `solid` over the
/// parts too small for one.
#[derive(Clone, Copy)]
pub struct CamoSet<'z> {
    pub solid: Option<&'z LoadedAsset>,
    pub pattern: Option<&'z LoadedAsset>,
    pub offset: [f32; 2],
    pub scale: f32,
}

/// Materials a camo swaps whole (gold, diamond, animated ones), by slot
/// address: base and camo material in pairs.
#[derive(Clone)]
pub struct CamoMaterials {
    pub replace: u16,
    pub pairs: Vec<(Ptr, Ptr)>,
    pub constants: [f32; 8],
}

#[derive(Clone, Copy)]
pub struct WeaponCamoView<'z> {
    load: &'z ZoneLoad,
    asset: &'z LoadedAsset,
}

impl<'z> WeaponCamoView<'z> {
    pub fn new(load: &'z ZoneLoad, asset: &'z LoadedAsset) -> Option<Self> {
        (asset.ty == AssetType::WeaponCamo).then_some(Self { load, asset })
    }

    fn word(&self, at: usize) -> u32 {
        self.asset
            .header
            .get(at..at + 4)
            .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    }

    fn pointer(&self, at: u32) -> Option<Ptr> {
        match self.word(at as usize) {
            0 | 0xFFFF_FFFE.. => None,
            raw => Ptr::decode(raw),
        }
    }

    pub fn name(&self) -> Option<&'z str> {
        core::str::from_utf8(self.load.blocks.cstr(self.pointer(0)?).ok()?).ok()
    }

    /// The images of a gun without a camo: (solid, pattern).
    pub fn base(&self) -> [Option<&'z LoadedAsset>; 2] {
        [SOLID_BASE, PATTERN_BASE]
            .map(|at| self.asset.field(at).map(|index| &self.load.assets[index]))
    }

    /// Every camo in the game's own order.
    pub fn sets(&self) -> Vec<CamoSet<'z>> {
        let Some(table) = self.pointer(SETS) else {
            return Vec::new();
        };
        let float = |p: Ptr| self.load.blocks.u32_at(p).map_or(0.0, f32::from_bits);
        (0..self.word(SET_COUNT))
            .map(|index| {
                let row = table.at(index * SET_SIZE);
                CamoSet {
                    solid: self.load.asset_in(self.asset, row),
                    pattern: self.load.asset_in(self.asset, row.at(4)),
                    offset: [float(row.at(8)), float(row.at(12))],
                    scale: float(row.at(16)),
                }
            })
            .collect()
    }

    /// The materials each camo swaps, in the same order; most swap none.
    pub fn materials(&self) -> Vec<Vec<CamoMaterials>> {
        let Some(table) = self.pointer(MATERIAL_SETS) else {
            return Vec::new();
        };
        let blocks = &self.load.blocks;
        (0..self.word(MATERIAL_SET_COUNT))
            .map(|index| {
                let set = table.at(index * MATERIAL_SET_SIZE);
                let count = blocks.u32_at(set).unwrap_or(0);
                let Ok(Some(rows)) = blocks.ptr_at(set.at(4)) else {
                    return Vec::new();
                };
                (0..count)
                    .filter_map(|index| {
                        let row = rows.at(index * MATERIAL_SIZE);
                        let head = blocks.u32_at(row).ok()?;
                        let base = blocks.ptr_at(row.at(4)).ok().flatten();
                        let worn = blocks.ptr_at(row.at(8)).ok().flatten();
                        Some(CamoMaterials {
                            replace: head as u16,
                            pairs: base
                                .zip(worn)
                                .into_iter()
                                .flat_map(|(base, worn)| {
                                    (0..head >> 16).map(move |i| (base.at(i * 4), worn.at(i * 4)))
                                })
                                .collect(),
                            constants: core::array::from_fn(|i| {
                                blocks
                                    .u32_at(row.at(12 + 4 * i as u32))
                                    .map_or(0.0, f32::from_bits)
                            }),
                        })
                    })
                    .collect()
            })
            .collect()
    }

    /// The material in a slot from [`Self::materials`].
    pub fn material_at(&self, slot: Ptr) -> Option<&'z LoadedAsset> {
        self.load.asset_in(self.asset, slot)
    }
}
