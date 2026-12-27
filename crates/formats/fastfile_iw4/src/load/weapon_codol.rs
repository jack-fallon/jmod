//! CoD Online weapons. CoD Online streams a weapon as one flat 3068-byte
//! record (MW2 splits it into a WeaponCompleteDef and a WeaponDef), whose
//! pointer fields are listed in [`FIELDS`] in the order they are streamed.
//! Field meanings were worked out from the streamed data, not from the game.
//!
//! Before its fields stream, the record is rewritten in place into MW2's
//! shape (see [`translate`]): the WeaponCompleteDef first, the WeaponDef
//! after it, then the lists MW2 reaches through pointers. Each field then
//! streams into its MW2 slot, so everything that reads MW2 weapons reads
//! CoD Online's unchanged.

use asset_iw4::size as sz;

use super::weapon::{Streamed, WeaponSoundNames, follow_snd_alias_custom, follow_xmodel_ptr};
use super::{AssetLinkSink, asset_ptr_at, asset_ptr_at_linked, follow_name};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, XFILE_BLOCK_VIRTUAL, ZoneError, ZonePtr, ZoneStream};

const WEAPON: usize = 3068;

#[derive(Clone, Copy)]
enum Field {
    /// A string.
    Str,
    /// An asset pointer.
    Asset(AssetType),
    /// A sound alias name (MW2's SndAliasCustom).
    Sound,
    /// A list of sounds, one per surface type (MW2's bounce sounds).
    SurfaceSounds,
    /// A list of (x, y) float points whose count is the u16 at `count`.
    Points { count: usize },
}

/// `N` fields from `start`, every 4 bytes, all of one kind.
const fn run<const N: usize>(start: usize, kind: Field) -> [(usize, Field); N] {
    let mut out = [(0, Field::Str); N];
    let mut i = 0;
    while i < N {
        out[i] = (start + 4 * i, kind);
        i += 1;
    }
    out
}

const HEAD: &[(usize, Field)] = &[
    (0x00, Field::Str),
    (0x04, Field::Str),
    (0x08, Field::Str),
    (0x0c, Field::Str),
    // Nine models (the gun, hands, world model and others, order unchecked).
    (0x10, Field::Asset(AssetType::XModel)),
    (0x14, Field::Asset(AssetType::XModel)),
    (0x18, Field::Asset(AssetType::XModel)),
    (0x1c, Field::Asset(AssetType::XModel)),
    (0x20, Field::Asset(AssetType::XModel)),
    (0x24, Field::Asset(AssetType::XModel)),
    (0x28, Field::Asset(AssetType::XModel)),
    (0x2c, Field::Asset(AssetType::XModel)),
    (0x30, Field::Asset(AssetType::XModel)),
    // The ballistic knife's blade (view, world).
    (0x34, Field::Asset(AssetType::XModel)),
    (0x38, Field::Asset(AssetType::XModel)),
];
/// Three lists of animation names, 48 apart; the last list stops at 47,
/// where the notetrack lists start.
const ANIMS: [(usize, Field); 143] = run(0x80, Field::Str);
/// Muzzle flashes (view, world), then the weapon's sounds.
const FLASHES: [(usize, Field); 2] = run(0x35c, Field::Asset(AssetType::Fx));
/// The last is a few Zombies rifles' own.
const SOUNDS: [(usize, Field); 50] = run(0x364, Field::Sound);

/// Bounce sounds, shell-eject effects (view, world, last shot view, last
/// shot world), reticle materials (centre, side) and on to the AI accuracy
/// graphs.
const MIDDLE: &[(usize, Field)] = &[
    (0x438, Field::SurfaceSounds),
    (0x440, Field::Asset(AssetType::Fx)),
    (0x444, Field::Asset(AssetType::Fx)),
    (0x448, Field::Asset(AssetType::Fx)),
    (0x44c, Field::Asset(AssetType::Fx)),
    (0x450, Field::Asset(AssetType::Material)),
    (0x454, Field::Asset(AssetType::Material)),
    // Heartbeat sensor display (background, ping and others).
    (0x52c, Field::Asset(AssetType::Material)),
    (0x530, Field::Asset(AssetType::Material)),
    (0x534, Field::Asset(AssetType::Material)),
    (0x538, Field::Asset(AssetType::Material)),
    // HUD icons, each followed by an aspect ratio.
    (0x540, Field::Asset(AssetType::Material)),
    (0x548, Field::Asset(AssetType::Material)),
    (0x550, Field::Asset(AssetType::Material)),
    // Ammo name and related names.
    (0x564, Field::Str),
    (0x56c, Field::Str),
    (0x57c, Field::Str),
    // Scope overlays: normal and EMP, each with a low-resolution copy.
    (0x684, Field::Asset(AssetType::Material)),
    (0x688, Field::Asset(AssetType::Material)),
    (0x68c, Field::Asset(AssetType::Material)),
    (0x690, Field::Asset(AssetType::Material)),
    // Physics collision for the dropped weapon.
    (0x758, Field::Asset(AssetType::PhysCollmap)),
    // Projectile model.
    (0x7b0, Field::Asset(AssetType::XModel)),
    // Projectile explosion and dud: effects, then sounds.
    (0x7b8, Field::Asset(AssetType::Fx)),
    (0x7bc, Field::Asset(AssetType::Fx)),
    (0x7c0, Field::Sound),
    (0x7c4, Field::Sound),
    // Projectile trail effect and ignition sound.
    (0x8cc, Field::Asset(AssetType::Fx)),
    (0x8f0, Field::Sound),
    // AI accuracy graphs (vs AI, vs player): names and points.
    (0x9a0, Field::Str),
    (0x9a8, Field::Points { count: 0x9b0 }),
    (0x9a4, Field::Str),
    (0x9ac, Field::Points { count: 0x9b2 }),
];

const TAIL: &[(usize, Field)] = &[
    // Turret use and drop hints.
    (0x9fc, Field::Str),
    (0xa00, Field::Str),
    (0xa20, Field::Str),
    // Fire and melee rumbles.
    (0xaa0, Field::Str),
    (0xaa4, Field::Str),
    (0xaa8, Field::Asset(AssetType::Tracer)),
    // Turret overheat sound, effect and barrel-spin rumble (as MW2, which
    // keeps the same order after the tracer).
    (0xac4, Field::Sound),
    (0xac8, Field::Asset(AssetType::Fx)),
    (0xacc, Field::Str),
];

/// Turret barrel spin (max, 4 up, 4 down) and missile cone sounds.
const TURRET_SOUNDS: [(usize, Field); 11] = run(0xadc, Field::Sound);
/// The Zombies minigun's barrel sounds.
const BARREL_SOUNDS: [(usize, Field); 6] = run(0xb48, Field::Sound);
/// Names, then the D-pad and other icons, after those.
const ICONS: &[(usize, Field)] = &[
    (0xb78, Field::Str),
    // The weapon an explosive bolt goes off as.
    (0xb84, Field::Str),
    (0xb90, Field::Asset(AssetType::Material)),
    (0xb94, Field::Asset(AssetType::Material)),
    (0xb98, Field::Asset(AssetType::Material)),
];

const FIELDS: &[&[(usize, Field)]] = &[
    HEAD,
    &ANIMS,
    &FLASHES,
    &SOUNDS,
    MIDDLE,
    TAIL,
    &TURRET_SOUNDS,
    &BARREL_SOUNDS,
    ICONS,
];

fn fields() -> impl Iterator<Item = (usize, Field)> {
    FIELDS.iter().flat_map(|f| f.iter().copied())
}

pub(super) fn load_weapon(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = s.alloc_load(4, WEAPON)?;
    let unmapped = first_unmapped_pointer(s, p)?;
    let raw = translate(s, p)?;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    let mut found = Streamed {
        weap_def: Some(p.at(DEF)),
        gun_xmodel_names: [None; 16],
        hand_xmodel_name: None,
        world_model_names: [None; 16],
        projectile_model_name: None,
        rocket_model_name: None,
        sound_names: WeaponSoundNames::default(),
        sz_xanims: Some(p.at(ANIM_LISTS)),
        sz_xanims_right: Some(p.at(ANIM_LISTS + ANIM_LIST)),
        sz_xanims_left: Some(p.at(ANIM_LISTS + 2 * ANIM_LIST)),
        display_name_at_0x8: None,
        hide_tags: Some(p.at(HIDE_TAGS)),
        alternate_weapon_name: None,
        kill_icon_name: None,
        dpad_icon_name: None,
        inline_reticle_names: [None; 4],
    };
    found.sound_names.notetrack_sound_keys = Some(p.at(NOTETRACKS));
    found.sound_names.notetrack_sound_values = Some(p.at(NOTETRACKS + NOTETRACK_LIST));
    found.sound_names.notetrack_rumble_keys = Some(p.at(NOTETRACKS + 2 * NOTETRACK_LIST));
    found.sound_names.notetrack_rumble_values = Some(p.at(NOTETRACKS + 3 * NOTETRACK_LIST));
    let mut name = None;
    let mut extra = 0;
    for (field, kind) in fields() {
        let place = place(field).unwrap_or_else(|| {
            extra += 1;
            Place::Extra(extra - 1)
        });
        let slot = p.at(place.offset());
        match kind {
            Field::Str => {
                let text = s.follow_string(p, place.offset())?;
                match place {
                    Place::Complete(0x00) => name = text,
                    Place::Complete(0x08) => found.display_name_at_0x8 = text,
                    Place::Complete(0x3c) => found.alternate_weapon_name = text,
                    _ => {}
                }
            }
            Field::Asset(AssetType::XModel) => {
                let model = follow_xmodel_ptr(s, links, slot)?;
                match place {
                    Place::Gun => found.gun_xmodel_names[0] = model,
                    Place::World => found.world_model_names[0] = model,
                    Place::Def(0x08) => found.hand_xmodel_name = model,
                    Place::Def(0x420) => found.projectile_model_name = model,
                    _ => {}
                }
            }
            Field::Asset(AssetType::Material) => {
                let fresh = asset_ptr_at_linked(s, links, AssetType::Material, slot)?;
                let icon = || material_name(s, slot, fresh);
                match place {
                    Place::Complete(0x48) => found.kill_icon_name = icon(),
                    Place::Complete(0x4c) => found.dpad_icon_name = icon(),
                    // The first weapon to use a crosshair carries it.
                    Place::Def(0x120) if fresh => found.inline_reticle_names[0] = icon(),
                    Place::Def(0x124) if fresh => found.inline_reticle_names[1] = icon(),
                    Place::Def(0x308) if fresh => found.inline_reticle_names[2] = icon(),
                    Place::Def(0x1ec) if fresh => found.inline_reticle_names[3] = icon(),
                    _ => {}
                }
            }
            Field::Asset(ty) => asset_ptr_at(s, links, ty, slot)?,
            Field::Sound => {
                let sound = follow_snd_alias_custom(s, slot)?;
                match place {
                    Place::Def(0x430) => found.sound_names.proj_explosion = sound,
                    Place::Def(0x470) => found.sound_names.proj_ignition_sound = sound,
                    Place::Def(off) => found.sound_names.note(off, sound),
                    _ => {}
                }
            }
            Field::SurfaceSounds => {
                let n = sz::SURF_TYPE_NUM;
                let entry = sz::SND_ALIAS_CUSTOM;
                if s.begin_body(slot)? {
                    let list = s.alloc_load(4, entry * n)?;
                    for i in 0..n {
                        found.sound_names.bounce[i] =
                            follow_snd_alias_custom(s, list.at(i * entry))?;
                    }
                }
            }
            Field::Points { count } => {
                let n = u16::from_le_bytes([raw[count], raw[count + 1]]) as usize;
                s.plain_array(p, place.offset(), 4, 8, n)?;
            }
        }
    }
    if let Some(field) = unmapped {
        return Err(ZoneError::UnmappedPointer {
            ty: AssetType::Weapon,
            field,
        });
    }
    // MW2 keeps the name in both halves and the accuracy graph points in
    // both; CoD Online streams one of each.
    if let Some(name) = name {
        s.fixup_slot(p.at(DEF), name)?;
    }
    for (complete, def) in [(0x68, 0x514), (0x6c, 0x518)] {
        let v = s.u32_at(p, DEF + def)?;
        s.write_u32_at(p, complete, v)?;
    }
    super::weapon::record_geometry(s, p, found)?;
    s.pop()
}

/// The name of the material in `slot`, found the way MW2's loader finds
/// icon names.
fn material_name(s: &ZoneStream<'_>, slot: Ptr, fresh: bool) -> Option<Ptr> {
    if fresh {
        return s.latest_material().and_then(|g| g.name);
    }
    match s.ptr_at(slot, 0) {
        Ok(ZonePtr::Offset(q)) => match s.ptr_at(s.resolve_alias(q), 0) {
            Ok(ZonePtr::Offset(n)) => Some(s.resolve_alias(n)),
            _ => None,
        },
        _ => None,
    }
}

// The translated record: MW2's WeaponCompleteDef, its WeaponDef, then the
// lists MW2 points at, then slots for CoD Online fields MW2 has no place
// for (they still stream, in CoD Online's order).
const DEF: usize = sz::WEAPON_COMPLETE_DEF;
const GUN_MODELS: usize = DEF + sz::WEAPON_DEF;
const WORLD_MODELS: usize = GUN_MODELS + 16 * 4;
const ANIM_LIST: usize = sz::WEAPON_ANIM_COUNT * 4;
const ANIM_LISTS: usize = WORLD_MODELS + 16 * 4;
const NOTETRACK_LIST: usize = 16 * 2;
const NOTETRACKS: usize = ANIM_LISTS + 3 * ANIM_LIST;
const BOUNCE_LIST: usize = sz::SURF_TYPE_NUM * 4;
const BOUNCE: usize = NOTETRACKS + 4 * NOTETRACK_LIST;
const LOCATION_DAMAGE: usize = BOUNCE + 2 * BOUNCE_LIST;
const EXTRA: usize = LOCATION_DAMAGE + 20 * 4;
/// Script strings of the gun model's bones a gun hides (`tag_acog_2`).
const HIDE_TAGS: usize = EXTRA + 4 * 48;
const HIDE_TAGS_LEN: usize = 32 * 2;
const _: () = assert!(HIDE_TAGS + HIDE_TAGS_LEN <= WEAPON);

/// WeaponCompleteDef bytes copied from CoD Online's record:
/// (MW2 start, MW2 end, CoD Online start).
const COMPLETE_RUNS: &[(usize, usize, usize)] = &[
    (0x00, 0x04, 0x000),
    (0x08, 0x0c, 0x008),
    (0x14, 0x20, 0x944),
    (0x20, 0x34, 0xb60),
    (0x34, 0x3c, 0x70c),
    (0x3c, 0x48, 0xb78),
    (0x48, 0x50, 0xb90),
    (0x50, 0x68, 0xb9c),
    (0x70, 0x74, 0xbbc),
];

/// WeaponDef bytes copied from CoD Online's record, as above. CoD Online
/// adds fields between these runs (two sounds after MW2's 0x7c, flags near
/// the end) and keeps MW2's pointed-at lists inline.
const DEF_RUNS: &[(usize, usize, usize)] = &[
    (0x008, 0x00c, 0x010),
    (0x028, 0x080, 0x33c),
    (0x080, 0x10c, 0x39c),
    (0x10c, 0x110, 0x438),
    (0x110, 0x1b0, 0x440),
    (0x1b0, 0x1d8, 0x504),
    // CoD Online's 0x28 is not MW2's rocket model: it names magazine
    // models (`mag_default_*_vmgun`) and is kept in an extra slot.
    (0x1dc, 0x1e0, 0x024),
    (0x1e4, 0x1ec, 0x02c),
    (0x1ec, 0x20c, 0x540),
    (0x20c, 0x240, 0x564),
    (0x240, 0x270, 0x59c),
    (0x270, 0x278, 0x5d0),
    (0x278, 0x27c, 0x5dc),
    (0x27c, 0x2c0, 0x5ec),
    (0x2c0, 0x330, 0x63c),
    (0x330, 0x38c, 0x6b0),
    (0x38c, 0x444, 0x71c),
    (0x44c, 0x4c4, 0x8cc),
    (0x4c4, 0x590, 0x958),
    (0x590, 0x5b4, 0xa28),
    (0x5b8, 0x654, 0xaa0),
    (0x655, 0x65f, 0xbbd),
    (0x65f, 0x662, 0xbc8),
    (0x662, 0x675, 0xbcc),
    (0x675, 0x684, 0xbe0),
];

/// MW2 pointer fields a run may cover with a CoD Online number; they are
/// cleared unless their source is one of CoD Online's pointer fields.
const COMPLETE_POINTERS: &[usize] = &[0x00, 0x08, 0x3c, 0x48, 0x4c];
const DEF_POINTERS: &[usize] = &[
    0x008, 0x048, 0x04c, 0x10c, 0x110, 0x114, 0x118, 0x11c, 0x120, 0x124, 0x1dc, 0x1e0, 0x1e4,
    0x1e8, 0x1ec, 0x1f4, 0x1fc, 0x20c, 0x214, 0x224, 0x308, 0x30c, 0x310, 0x314, 0x3c8, 0x420,
    0x428, 0x42c, 0x430, 0x434, 0x44c, 0x450, 0x46c, 0x470, 0x50c, 0x510, 0x514, 0x518, 0x568,
    0x56c, 0x58c, 0x5b8, 0x5bc, 0x5c0, 0x5dc, 0x5e0, 0x5e4,
];

/// CoD Online animation slot for each of MW2's (slot 0, the root, is
/// empty): CoD Online adds slots 9, 11, 36 to 44 and 47.
fn anim_source(mw2: usize) -> Option<usize> {
    match mw2 {
        1..=9 => Some(mw2 - 1),
        10 => Some(10),
        11..=34 => Some(mw2 + 1),
        35 => Some(45),
        36 => Some(46),
        _ => None,
    }
}

const ANIM_SETS: usize = 0x80;
const ANIM_SET: usize = 48 * 4;
/// MW2's WeaponDef `noDualWield` flag.
const NO_DUAL_WIELD: usize = 0x66b;
/// Notetrack sound keys and values, rumble keys and values: 16 script
/// strings each.
const CODOL_NOTETRACKS: usize = 0x2bc;
const CODOL_HIDE_TAGS: usize = 0x3c;
/// Parallel and perpendicular bounce factors, one per surface type.
const CODOL_BOUNCE: usize = 0x7d4;
/// Damage multiplier per hit location.
const CODOL_LOCATION_DAMAGE: usize = 0xa4c;

/// Where a CoD Online field lives in the translated record.
#[derive(Clone, Copy)]
enum Place {
    Complete(usize),
    Def(usize),
    Gun,
    World,
    Anim(usize),
    Extra(usize),
}

impl Place {
    fn offset(self) -> usize {
        match self {
            Place::Complete(off) => off,
            Place::Def(off) => DEF + off,
            Place::Gun => GUN_MODELS,
            Place::World => WORLD_MODELS,
            Place::Anim(off) => ANIM_LISTS + off,
            Place::Extra(i) => EXTRA + 4 * i,
        }
    }
}

/// The MW2 place of a CoD Online field, or `None` for one MW2 lacks.
fn place(codol: usize) -> Option<Place> {
    let run = |runs: &[(usize, usize, usize)]| {
        runs.iter()
            .find(|&&(lo, hi, src)| (src..src + hi - lo).contains(&codol))
            .map(|&(lo, _, src)| lo + codol - src)
    };
    if let Some(off) = run(COMPLETE_RUNS) {
        return Some(Place::Complete(off));
    }
    if let Some(off) = run(DEF_RUNS) {
        return Some(Place::Def(off));
    }
    match codol {
        0x14 => return Some(Place::Gun),
        0x1c => return Some(Place::World),
        _ => {}
    }
    if (ANIM_SETS..CODOL_NOTETRACKS).contains(&codol) {
        let (set, slot) = (
            (codol - ANIM_SETS) / ANIM_SET,
            (codol - ANIM_SETS) % ANIM_SET / 4,
        );
        let mw2 = (0..sz::WEAPON_ANIM_COUNT).find(|&k| anim_source(k) == Some(slot))?;
        return Some(Place::Anim(set * ANIM_LIST + 4 * mw2));
    }
    None
}

/// Where a field of CoD Online's weapon record (as a weapon attachment
/// names it) sits in MW2's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodolWeaponField {
    /// An offset in MW2's WeaponCompleteDef.
    Complete(usize),
    /// An offset in MW2's WeaponDef.
    Def(usize),
    /// An animation: list 0 (the gun), 1 (right hand) or 2 (left hand), and
    /// MW2's slot in it. The two after MW2's last are the quick reloads
    /// (`weap_anim_extra`).
    Anim { list: usize, slot: usize },
}

/// MW2's place of CoD Online weapon field `field`, or `None` for one MW2
/// has no place for.
pub fn codol_weapon_field(field: usize) -> Option<CodolWeaponField> {
    // The quick reloads (a full magazine, an empty one), which take the
    // slots jmod adds after MW2's.
    if (ANIM_SETS..CODOL_NOTETRACKS).contains(&field) {
        let list = (field - ANIM_SETS) / ANIM_SET;
        match (field - ANIM_SETS) % ANIM_SET / 4 {
            9 => return Some(CodolWeaponField::Anim { list, slot: sz::WEAPON_ANIM_COUNT }),
            11 => {
                return Some(CodolWeaponField::Anim { list, slot: sz::WEAPON_ANIM_COUNT + 1 });
            }
            _ => {}
        }
    }
    match place(field)? {
        Place::Complete(off) => Some(CodolWeaponField::Complete(off)),
        Place::Def(off) => Some(CodolWeaponField::Def(off)),
        Place::Gun | Place::World | Place::Extra(_) => None,
        Place::Anim(off) => Some(CodolWeaponField::Anim {
            list: off / ANIM_LIST,
            slot: off % ANIM_LIST / 4,
        }),
    }
}

/// Rewrites the CoD Online record at `p` into MW2's shape and returns the
/// original bytes. Pointer fields keep their streamed markers, so each one
/// still streams, now from its MW2 slot.
fn translate(s: &mut ZoneStream<'_>, p: Ptr) -> Result<[u8; WEAPON]> {
    let mut raw = [0u8; WEAPON];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = s.u8_at(p, i)?;
    }
    let mut out = [0u8; WEAPON];
    let mut copy = |dst: usize, src: usize, len: usize| {
        out[dst..dst + len].copy_from_slice(&raw[src..src + len])
    };
    for &(lo, hi, src) in COMPLETE_RUNS {
        copy(lo, src, hi - lo);
    }
    for &(lo, hi, src) in DEF_RUNS {
        copy(DEF + lo, src, hi - lo);
    }
    // Lists MW2 points at.
    for set in 0..3 {
        for k in 0..sz::WEAPON_ANIM_COUNT {
            if let Some(slot) = anim_source(k) {
                let src = ANIM_SETS + set * ANIM_SET + 4 * slot;
                if src < CODOL_NOTETRACKS {
                    copy(ANIM_LISTS + set * ANIM_LIST + 4 * k, src, 4);
                }
            }
        }
    }
    copy(GUN_MODELS, 0x14, 4);
    copy(WORLD_MODELS, 0x1c, 4);
    copy(NOTETRACKS, CODOL_NOTETRACKS, 4 * NOTETRACK_LIST);
    copy(HIDE_TAGS, CODOL_HIDE_TAGS, HIDE_TAGS_LEN);
    copy(BOUNCE, CODOL_BOUNCE, 2 * BOUNCE_LIST);
    copy(LOCATION_DAMAGE, CODOL_LOCATION_DAMAGE, 20 * 4);
    // CoD Online fields MW2 has no place for, in streaming order.
    let mut extra = 0;
    for (field, _) in fields() {
        if place(field).is_none() {
            copy(EXTRA + 4 * extra, field, 4);
            extra += 1;
        }
    }
    let mut clear = |dst: usize, src: Option<usize>| {
        if !src.is_some_and(|src| fields().any(|(f, _)| f == src)) {
            out[dst..dst + 4].fill(0);
        }
    };
    let source = |runs: &[(usize, usize, usize)], off: usize| {
        runs.iter()
            .find(|&&(lo, hi, _)| (lo..hi).contains(&off))
            .map(|&(lo, _, src)| src + off - lo)
    };
    for &off in COMPLETE_POINTERS {
        clear(off, source(COMPLETE_RUNS, off));
    }
    for &off in DEF_POINTERS {
        clear(DEF + off, source(DEF_RUNS, off));
    }
    // MW2's noDualWield has no CoD Online field (it makes akimbo guns
    // through attachments), and the byte copied there reads false: every
    // gun has right- and left-hand clips, so jmod would build a second,
    // left-hand gun for each.
    out[DEF + NO_DUAL_WIELD] = 1;
    for (i, w) in out.chunks_exact(4).enumerate() {
        s.write_u32_at(p, 4 * i, u32::from_le_bytes([w[0], w[1], w[2], w[3]]))?;
    }
    // Pointers to the lists, and from the WeaponCompleteDef to its WeaponDef.
    let lists = [
        (0x04, DEF),
        (0x10, ANIM_LISTS),
        (DEF + 0x0c, ANIM_LISTS + ANIM_LIST),
        (DEF + 0x10, ANIM_LISTS + 2 * ANIM_LIST),
        (DEF + 0x04, GUN_MODELS),
        (DEF + 0x1d8, WORLD_MODELS),
        (DEF + 0x18, NOTETRACKS),
        (DEF + 0x1c, NOTETRACKS + NOTETRACK_LIST),
        (DEF + 0x20, NOTETRACKS + 2 * NOTETRACK_LIST),
        (DEF + 0x24, NOTETRACKS + 3 * NOTETRACK_LIST),
        (DEF + 0x444, BOUNCE),
        (DEF + 0x448, BOUNCE + BOUNCE_LIST),
        (DEF + 0x5b4, LOCATION_DAMAGE),
    ];
    for (field, list) in lists {
        s.fixup_slot(p.at(field), p.at(list))?;
    }
    Ok(raw)
}

/// A sound alias name: a 4-byte record holding the name. A reference to
/// one loaded earlier is left as it is.
fn follow_sound(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<()> {
    match s.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(()),
        ZonePtr::Offset(q) => {
            s.note_offset(q);
            Ok(())
        }
        _ => {
            if s.begin_body(slot)? {
                let n = s.alloc_load(4, asset_iw4::size::SND_ALIAS_CUSTOM)?;
                follow_name(s, n, 0)?;
            }
            Ok(())
        }
    }
}

/// The first field holding an inline pointer that [`FIELDS`] does not list.
fn first_unmapped_pointer(s: &ZoneStream<'_>, p: Ptr) -> Result<Option<usize>> {
    for field in (0..WEAPON).step_by(4) {
        if fields().any(|(f, _)| f == field) {
            continue;
        }
        // Raw values: most fields are not pointers at all.
        if matches!(s.u32_at(p, field)?, 0xffff_ffff | 0xffff_fffe) {
            return Ok(Some(field));
        }
    }
    Ok(None)
}

/// CoD Online's asset types after MW2's last (0x2A): weapon attachments,
/// net constant strings and marketplace data.
pub const CODOL_WEAPON_ATTACH: u32 = 43;

/// One override of a CoD Online weapon attachment: the weapon record field
/// (CoD Online's layout), how the value applies, and the value as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodolAttachOverride<'a> {
    pub field: u32,
    pub kind: u32,
    pub value: &'a str,
}

/// A CoD Online weapon attachment (asset type 43) as loaded in zone memory:
/// a name and the weapon fields it changes.
pub struct CodolAttachment<'a, 'z> {
    stream: &'a ZoneStream<'z>,
    header: Ptr,
    list: Option<Ptr>,
    count: usize,
}

impl<'a> CodolAttachment<'a, '_> {
    const OVERRIDE: usize = 12;

    fn text(&self, p: Ptr, field: usize) -> &'a str {
        match self.stream.ptr_at(p, field) {
            Ok(ZonePtr::Offset(q)) => self.stream.cstr(self.stream.resolve_alias(q)).unwrap_or(""),
            _ => "",
        }
    }

    pub fn name(&self) -> &'a str {
        self.text(self.header, 0)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn get(&self, i: usize) -> Option<CodolAttachOverride<'a>> {
        let list = self.list.filter(|_| i < self.count)?;
        let at = i * Self::OVERRIDE;
        Some(CodolAttachOverride {
            field: self.stream.u32_at(list, at).ok()?,
            kind: self.stream.u32_at(list, at + 4).ok()?,
            value: self.text(list, at + 8),
        })
    }

    pub fn overrides(&self) -> impl Iterator<Item = CodolAttachOverride<'a>> + '_ {
        (0..self.count).filter_map(|i| self.get(i))
    }
}

/// Loads one of CoD Online's own asset types (`type_id` from its asset
/// directory) from its table slot. Returns `Ok(false)` for a type with no
/// loader yet.
pub fn load_codol_asset_at(s: &mut ZoneStream<'_>, type_id: u32, slot: Ptr) -> Result<bool> {
    load_codol_asset_with(s, type_id, slot, &mut |_| {})
}

/// [`load_codol_asset_at`], handing each weapon attachment read to `found`.
/// An attachment that is only a reference to one loaded earlier is not
/// handed on.
pub fn load_codol_asset_with(
    s: &mut ZoneStream<'_>,
    type_id: u32,
    slot: Ptr,
    found: &mut dyn FnMut(&CodolAttachment<'_, '_>),
) -> Result<bool> {
    let pointer = s.ptr_at(slot, 0)?;
    if !matches!(pointer, ZonePtr::Following | ZonePtr::Insert) {
        if let ZonePtr::Offset(target) = pointer {
            s.note_offset(target);
        }
        return Ok(true);
    }
    s.push(crate::zone::XFILE_BLOCK_TEMP)?;
    let result = match type_id {
        CODOL_WEAPON_ATTACH => {
            s.begin_body_with_insert(slot)?;
            load_weapon_attach(s).map(|(header, list, count)| {
                let stream: &ZoneStream<'_> = s;
                found(&CodolAttachment {
                    stream,
                    header,
                    list,
                    count,
                });
                true
            })
        }
        _ => Ok(false),
    };
    s.pop()?;
    result
}

/// A weapon attachment: a name and a list of 12-byte overrides (weapon
/// field, kind, value); every inline value is a string, such as
/// `[=] 1.25`, `[r] <w> <w>_reflex` or a sound name.
fn load_weapon_attach(s: &mut ZoneStream<'_>) -> Result<(Ptr, Option<Ptr>, usize)> {
    const ATTACH: usize = 12;
    const OVERRIDE: usize = 12;
    let p = s.alloc_load(4, ATTACH)?;
    let count = s.u32_at(p, 4)? as usize;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    follow_name(s, p, 0)?;
    let list = s.follow_array(p, 8, 4, OVERRIDE, count)?;
    if let Some(list) = list {
        for i in 0..count {
            follow_name(s, list, i * OVERRIDE + 8)?;
        }
    }
    s.pop()?;
    Ok((p, list, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fields MW2 has no place for fit their slots.
    #[test]
    fn extra_fields_fit() {
        let extra = fields().filter(|(field, _)| place(*field).is_none()).count();
        assert!(EXTRA + 4 * extra <= WEAPON, "{extra} extra fields");
    }
}
