//! COD4 (IW3) technique slots by name onto MW2's. COD4 has no fog-volume
//! ("dfog") variants: each MW2 dfog slot takes its plain COD4 slot.

use crate::t5_tech_map::{IW4_TECHNIQUE_TYPE_COUNT, IW4_TECHNIQUE_TYPE_NAMES};

pub const IW3_TECHNIQUE_TYPE_COUNT: usize = 34;

pub const IW3_TECHNIQUE_TYPE_NAMES: [&str; IW3_TECHNIQUE_TYPE_COUNT] = [
    "depth prepass",
    "build floatz",
    "build shadowmap depth",
    "build shadowmap color",
    "unlit",
    "emissive",
    "emissive shadow",
    "lit",
    "lit sun",
    "lit sun shadow",
    "lit spot",
    "lit spot shadow",
    "lit omni",
    "lit omni shadow",
    "lit instanced",
    "lit instanced sun",
    "lit instanced sun shadow",
    "lit instanced spot",
    "lit instanced spot shadow",
    "lit instanced omni",
    "lit instanced omni shadow",
    "light spot",
    "light omni",
    "light spot shadow",
    "fakelight normal",
    "fakelight view",
    "sunlight preview",
    "case texture",
    "solid wireframe",
    "shaded wireframe",
    "shadowcookie caster",
    "shadowcookie receiver",
    "debug bumpmap",
    "debug bumpmap instanced",
];

const STATE_BITS_ENTRY_UNUSED: u8 = 0xFF;

/// The COD4 slot an MW2 slot reads, by name.
pub fn iw4_slot_to_iw3(iw4_slot: usize) -> Option<usize> {
    let name = IW4_TECHNIQUE_TYPE_NAMES.get(iw4_slot)?;
    let name = name.strip_suffix(" dfog").unwrap_or(name);
    IW3_TECHNIQUE_TYPE_NAMES.iter().position(|n| *n == name)
}

pub fn remap_iw3_state_bits_entry(
    iw3: &[u8; IW3_TECHNIQUE_TYPE_COUNT],
) -> [u8; IW4_TECHNIQUE_TYPE_COUNT] {
    let mut out = [STATE_BITS_ENTRY_UNUSED; IW4_TECHNIQUE_TYPE_COUNT];
    for (iw4_slot, value) in out.iter_mut().enumerate() {
        if let Some(iw3_slot) = iw4_slot_to_iw3(iw4_slot) {
            *value = iw3[iw3_slot];
        }
    }
    out
}

/// The same remap onto MW3's slots, for a COD4 material that takes an MW3
/// technique set.
pub fn remap_iw3_state_bits_entry_iw5(
    iw3: &[u8; IW3_TECHNIQUE_TYPE_COUNT],
) -> [u8; crate::iw5_tech_map::IW5_TECHNIQUE_TYPE_COUNT] {
    let mut out = [STATE_BITS_ENTRY_UNUSED; crate::iw5_tech_map::IW5_TECHNIQUE_TYPE_COUNT];
    for (slot, value) in out.iter_mut().enumerate() {
        let name = crate::iw5_tech_map::IW5_TECHNIQUE_TYPE_NAMES[slot];
        let name = name.strip_suffix(" dfog").unwrap_or(name);
        if let Some(iw3_slot) = IW3_TECHNIQUE_TYPE_NAMES.iter().position(|n| *n == name) {
            *value = iw3[iw3_slot];
        }
    }
    out
}

/// World at War's technique slots (OpenAssetTools T4), named as COD4 names
/// them. WaW adds fade, charred and reflected variants.
pub const T4_TECHNIQUE_TYPE_COUNT: usize = 59;

pub const T4_TECHNIQUE_TYPE_NAMES: [&str; T4_TECHNIQUE_TYPE_COUNT] = [
    "depth prepass",
    "build floatz",
    "build shadowmap depth",
    "build shadowmap color",
    "unlit",
    "emissive",
    "emissive shadow",
    "emissive reflected",
    "lit",
    "lit fade",
    "lit sun",
    "lit sun fade",
    "lit sun shadow",
    "lit sun shadow fade",
    "lit spot",
    "lit spot fade",
    "lit spot shadow",
    "lit spot shadow fade",
    "lit omni",
    "lit omni fade",
    "lit omni shadow",
    "lit omni shadow fade",
    "lit charred",
    "lit fade charred",
    "lit sun charred",
    "lit sun fade charred",
    "lit sun shadow charred",
    "lit sun shadow fade charred",
    "lit spot charred",
    "lit spot fade charred",
    "lit spot shadow charred",
    "lit spot shadow fade charred",
    "lit omni charred",
    "lit omni fade charred",
    "lit omni shadow charred",
    "lit omni shadow fade charred",
    "lit instanced",
    "lit instanced sun",
    "lit instanced sun shadow",
    "lit instanced spot",
    "lit instanced spot shadow",
    "lit instanced omni",
    "lit instanced omni shadow",
    "light spot",
    "light omni",
    "light spot shadow",
    "light spot charred",
    "light omni charred",
    "light spot shadow charred",
    "fakelight normal",
    "fakelight view",
    "sunlight preview",
    "case texture",
    "solid wireframe",
    "shaded wireframe",
    "shadowcookie caster",
    "shadowcookie receiver",
    "debug bumpmap",
    "debug bumpmap instanced",
];

/// A WaW state-bits entry as COD4's: each COD4 slot takes WaW's slot of the
/// same name (the plain, unfaded, uncharred variant).
pub fn t4_entry_as_iw3(t4: &[u8]) -> [u8; IW3_TECHNIQUE_TYPE_COUNT] {
    let mut out = [STATE_BITS_ENTRY_UNUSED; IW3_TECHNIQUE_TYPE_COUNT];
    for (slot, value) in out.iter_mut().enumerate() {
        if let Some(t4_slot) = T4_TECHNIQUE_TYPE_NAMES
            .iter()
            .position(|n| *n == IW3_TECHNIQUE_TYPE_NAMES[slot])
            && let Some(&v) = t4.get(t4_slot)
        {
            *value = v;
        }
    }
    out
}

/// Where a COD4-family material keeps its fields, by game.
#[derive(Clone, Copy, Debug)]
pub struct Iw3MaterialLayout {
    pub entry: usize,
    pub entry_len: usize,
    pub texture_count: usize,
    pub constant_count: usize,
    pub state_bits_count: usize,
    pub state_flags: usize,
    pub camera_region: usize,
    pub technique_set: usize,
    pub texture_table: usize,
    pub constant_table: usize,
    pub state_bits_table: usize,
    pub texture: usize,
    pub texture_image: usize,
}

pub const IW3_MATERIAL: Iw3MaterialLayout = Iw3MaterialLayout {
    entry: 24,
    entry_len: IW3_TECHNIQUE_TYPE_COUNT,
    texture_count: 58,
    constant_count: 59,
    state_bits_count: 60,
    state_flags: 61,
    camera_region: 62,
    technique_set: 64,
    texture_table: 68,
    constant_table: 72,
    state_bits_table: 76,
    texture: 12,
    texture_image: 8,
};

pub const T4_MATERIAL: Iw3MaterialLayout = Iw3MaterialLayout {
    entry: 32,
    entry_len: T4_TECHNIQUE_TYPE_COUNT,
    texture_count: 91,
    constant_count: 92,
    state_bits_count: 93,
    state_flags: 94,
    camera_region: 95,
    technique_set: 96,
    texture_table: 100,
    constant_table: 104,
    state_bits_table: 108,
    texture: 16,
    texture_image: 12,
};

impl Iw3MaterialLayout {
    pub fn of(shape: fastfile_iw3::ZoneShape) -> &'static Self {
        match shape {
            fastfile_iw3::ZoneShape::Iw3 => &IW3_MATERIAL,
            fastfile_iw3::ZoneShape::T4 => &T4_MATERIAL,
        }
    }

    /// The material's state-bits entry in COD4's 34 slots.
    pub fn read_entry(
        &self,
        s: &fastfile_iw3::ZoneStream<'_>,
        header: fastfile_iw3::Ptr,
    ) -> Option<[u8; IW3_TECHNIQUE_TYPE_COUNT]> {
        let bytes = s.slice_at(header, self.entry, self.entry_len).ok()?;
        Some(match s.shape() {
            fastfile_iw3::ZoneShape::Iw3 => bytes.try_into().ok()?,
            fastfile_iw3::ZoneShape::T4 => t4_entry_as_iw3(bytes),
        })
    }
}
