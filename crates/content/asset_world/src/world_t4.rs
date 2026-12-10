//! World at War (T4) maps through the COD4 readers. WaW zones share COD4's
//! stream (`ZoneShape::T4`); their world, collision, ComWorld and map-entity
//! headers are rearranged into COD4's layout as they are captured (tables
//! generated field by field from OpenAssetTools' IW3 and T4 headers), and the
//! few array elements whose layout changed are read through `Iw3Layout`.

use fastfile_iw3::{Ptr, ZoneShape, ZoneStream};

use crate::Iw3Header;

/// Copies from a WaW header into a COD4-shaped one: `(t4 offset, iw3 offset, bytes)`.
pub(crate) struct Transcode {
    pub t4_len: usize,
    pub iw3_len: usize,
    pub fields: &'static [(u16, u16, u8)],
}

impl Transcode {
    fn apply(&self, t4: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; self.iw3_len];
        for &(from, to, len) in self.fields {
            let (from, to, len) = (usize::from(from), usize::from(to), usize::from(len));
            if let (Some(src), Some(dst)) = (t4.get(from..from + len), out.get_mut(to..to + len)) {
                dst.copy_from_slice(src);
            }
        }
        out
    }
}

/// The asset headers the COD4 lane keeps a copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iw3HeaderKind {
    GfxWorld,
    ClipMap,
    ComWorld,
    MapEnts,
}

impl Iw3HeaderKind {
    fn table(self) -> &'static Transcode {
        match self {
            Self::GfxWorld => &GFX_WORLD,
            Self::ClipMap => &CLIP_MAP,
            Self::ComWorld => &COM_WORLD,
            Self::MapEnts => &MAP_ENTS,
        }
    }
}

impl Iw3Header {
    /// A copy of the header in COD4's layout, whichever game's zone it is in.
    pub fn capture_kind(s: &ZoneStream<'_>, header: Ptr, kind: Iw3HeaderKind) -> Option<Self> {
        let table = kind.table();
        match s.shape() {
            ZoneShape::Iw3 => Self::capture(s, header, table.iw3_len),
            ZoneShape::T4 => {
                let raw = s.slice_at(header, 0, table.t4_len).ok()?;
                let mut bytes = table.apply(raw);
                if kind == Iw3HeaderKind::GfxWorld {
                    // WaW has no decal split: every static surface draws
                    // in the one list.
                    bytes.copy_within(584..588, 588);
                }
                Some(Self(bytes))
            }
        }
    }
}

/// Element layouts that moved between COD4 and WaW.
#[derive(Clone, Copy, Debug)]
pub struct Iw3Layout {
    pub surface: usize,
    pub surface_material: usize,
    pub surface_lightmap: usize,
    pub surface_probe: usize,
    pub surface_primary_light: usize,
    pub surface_bounds: usize,
    pub aabb: usize,
    pub aabb_smodel_count: usize,
    pub aabb_smodel_indexes: usize,
    pub aabb_children: usize,
    /// COD4 keeps a no-decal surface range per node; WaW does not.
    pub aabb_no_decal: Option<(usize, usize)>,
    pub primary_light: usize,
    /// Where the floats after a primary light's type bytes begin, minus COD4's 4.
    pub primary_light_shift: usize,
    pub smodel_draw_inst: usize,
    pub smodel_probe: usize,
    pub smodel_primary_light: usize,
    pub collision_partition: usize,
    /// `CollisionAabbTree`: (half size, material index, child count).
    /// WaW keeps the material and child count before the half size.
    pub collision_aabb: (usize, usize, usize),
}

pub const IW3_LAYOUT: Iw3Layout = Iw3Layout {
    surface: 48,
    surface_material: 16,
    surface_lightmap: 20,
    surface_probe: 21,
    surface_primary_light: 22,
    surface_bounds: 24,
    aabb: 44,
    aabb_smodel_count: 34,
    aabb_smodel_indexes: 36,
    aabb_children: 40,
    aabb_no_decal: Some((30, 32)),
    primary_light: 68,
    primary_light_shift: 0,
    smodel_draw_inst: 76,
    smodel_probe: 68,
    smodel_primary_light: 69,
    collision_partition: 12,
    collision_aabb: (12, 24, 26),
};

pub const T4_LAYOUT: Iw3Layout = Iw3Layout {
    surface: 52,
    surface_material: 20,
    surface_lightmap: 24,
    surface_probe: 25,
    surface_primary_light: 26,
    surface_bounds: 28,
    aabb: 40,
    aabb_smodel_count: 30,
    aabb_smodel_indexes: 32,
    aabb_children: 36,
    aabb_no_decal: None,
    primary_light: 72,
    primary_light_shift: 4,
    smodel_draw_inst: 92,
    smodel_probe: 70,
    smodel_primary_light: 71,
    collision_partition: 20,
    collision_aabb: (16, 12, 14),
};

impl Iw3Layout {
    pub fn of(s: &ZoneStream<'_>) -> &'static Iw3Layout {
        match s.shape() {
            ZoneShape::Iw3 => &IW3_LAYOUT,
            ZoneShape::T4 => &T4_LAYOUT,
        }
    }
}

/// `GfxWorld`: WaW (800 bytes) -> COD4 (732 bytes), field by field.
pub(crate) const GFX_WORLD: Transcode = Transcode { t4_len: 800, iw3_len: 732, fields: &[
    (0, 0, 4),
    (4, 4, 4),
    (8, 8, 4),
    (12, 12, 4),
    (16, 16, 4),
    (20, 20, 4),
    (24, 24, 4),
    (32, 32, 4),
    (36, 36, 4),
    (40, 40, 4),
    (44, 44, 1),
    (52, 48, 4),
    (56, 52, 4),
    (60, 56, 4),
    (64, 60, 4),
    (68, 64, 4),
    (72, 68, 4),
    (80, 72, 64),
    (144, 136, 4),
    (148, 140, 12),
    (160, 152, 4),
    (164, 156, 4),
    (168, 160, 12),
    (180, 172, 12),
    (192, 184, 1),
    (196, 188, 12),
    (216, 200, 4),
    (220, 204, 12),
    (232, 216, 4),
    (236, 220, 4),
    (240, 224, 4),
    (244, 228, 4),
    (248, 232, 4),
    (252, 236, 4),
    (264, 240, 4),
    (268, 244, 4),
    (272, 248, 4),
    (276, 252, 4),
    (280, 256, 4),
    (284, 260, 4),
    (288, 264, 4),
    (292, 268, 4),
    (296, 272, 1),
    (300, 276, 4),
    (304, 280, 6),
    (310, 286, 6),
    (316, 292, 4),
    (320, 296, 4),
    (324, 300, 4),
    (328, 304, 4),
    (332, 308, 4),
    (336, 312, 4),
    (340, 316, 4),
    (344, 320, 4),
    (348, 324, 4),
    (352, 328, 4),
    (356, 332, 4),
    (360, 336, 4),
    (364, 340, 4),
    (368, 344, 12),
    (380, 356, 12),
    (392, 368, 4),
    (396, 372, 4),
    (400, 376, 4),
    (404, 380, 1),
    (408, 384, 4),
    (412, 388, 4),
    (416, 392, 4),
    (420, 396, 4),
    (424, 400, 4),
    (428, 404, 4),
    (432, 408, 4),
    (436, 412, 4),
    (440, 416, 4),
    (444, 420, 4),
    (448, 424, 4),
    (452, 428, 4),
    (456, 432, 4),
    (460, 436, 4),
    (464, 440, 4),
    (468, 444, 4),
    (472, 448, 4),
    (476, 452, 4),
    (480, 456, 4),
    (484, 460, 4),
    (488, 464, 12),
    (500, 476, 64),
    (564, 540, 4),
    (568, 544, 4),
    (572, 548, 4),
    (576, 552, 4),
    (580, 556, 4),
    (584, 560, 8),
    (592, 568, 4),
    (596, 572, 4),
    (600, 576, 4),
    (604, 580, 4),
    (608, 584, 4),
    (612, 592, 4),
    (616, 596, 4),
    (620, 600, 4),
    (624, 604, 4),
    (628, 608, 4),
    (632, 612, 4),
    (636, 616, 4),
    (640, 620, 4),
    (644, 624, 12),
    (656, 636, 12),
    (668, 648, 4),
    (672, 652, 4),
    (676, 656, 4),
    (680, 660, 4),
    (684, 664, 4),
    (688, 668, 4),
    (692, 672, 4),
    (696, 676, 4),
    (700, 680, 4),
    (704, 684, 8),
    (712, 692, 8),
    (720, 700, 8),
    (728, 708, 24),
]};
/// `clipMap_t`: WaW (332 bytes) -> COD4 (284 bytes), field by field.
pub(crate) const CLIP_MAP: Transcode = Transcode { t4_len: 332, iw3_len: 284, fields: &[
    (0, 0, 4),
    (4, 4, 4),
    (8, 8, 4),
    (12, 12, 4),
    (16, 16, 4),
    (20, 20, 4),
    (24, 24, 4),
    (28, 28, 4),
    (32, 32, 4),
    (36, 36, 4),
    (40, 40, 4),
    (44, 44, 4),
    (48, 48, 4),
    (52, 52, 4),
    (56, 56, 4),
    (60, 60, 4),
    (64, 64, 4),
    (68, 68, 4),
    (72, 72, 4),
    (76, 76, 4),
    (80, 80, 4),
    (84, 84, 4),
    (88, 88, 4),
    (92, 92, 4),
    (112, 96, 4),
    (116, 100, 4),
    (120, 104, 4),
    (124, 108, 4),
    (128, 112, 4),
    (132, 116, 4),
    (136, 120, 4),
    (140, 124, 4),
    (144, 128, 4),
    (148, 132, 4),
    (152, 136, 4),
    (156, 140, 2),
    (160, 144, 4),
    (164, 148, 4),
    (168, 152, 4),
    (172, 156, 4),
    (176, 160, 4),
    (180, 164, 4),
    (184, 168, 4),
    (188, 172, 12),
    (200, 184, 12),
    (212, 196, 4),
    (216, 200, 2),
    (218, 202, 2),
    (220, 204, 4),
    (224, 208, 4),
    (228, 212, 12),
    (240, 224, 12),
    (252, 236, 4),
    (256, 240, 2),
    (262, 244, 4),
    (272, 248, 8),
    (280, 256, 8),
    (288, 264, 8),
    (304, 272, 8),
    (328, 280, 4),
]};
/// `ComWorld`: WaW (64 bytes) -> COD4 (16 bytes), field by field.
pub(crate) const COM_WORLD: Transcode = Transcode { t4_len: 64, iw3_len: 16, fields: &[
    (0, 0, 4),
    (4, 4, 4),
    (8, 8, 4),
    (12, 12, 4),
]};
/// `MapEnts`: WaW (12 bytes) -> COD4 (12 bytes), field by field.
pub(crate) const MAP_ENTS: Transcode = Transcode { t4_len: 12, iw3_len: 12, fields: &[
    (0, 0, 4),
    (4, 4, 4),
    (8, 8, 4),
]};
