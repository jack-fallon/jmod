//! CoD Online weapons. CoD Online streams a weapon as one flat 3068-byte
//! record (MW2 splits it into a WeaponCompleteDef and a WeaponDef), whose
//! pointer fields are listed in [`FIELDS`] in the order they are streamed.
//! Field meanings were worked out from the streamed data, not from the game.

use super::{AssetLinkSink, asset_ptr_at, follow_name};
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
];
/// Three lists of 48 animation names.
const ANIMS: [(usize, Field); 144] = run(0x80, Field::Str);
/// Muzzle flashes (view, world), then the weapon's sounds.
const FLASHES: [(usize, Field); 2] = run(0x35c, Field::Asset(AssetType::Fx));
const SOUNDS: [(usize, Field); 49] = run(0x364, Field::Sound);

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
/// A name, then the D-pad and other icons, after the turret sounds.
const ICONS: &[(usize, Field)] = &[
    (0xb78, Field::Str),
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
    ICONS,
];

fn fields() -> impl Iterator<Item = (usize, Field)> {
    FIELDS.iter().flat_map(|f| f.iter().copied())
}

pub(super) fn load_weapon(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = s.alloc_load(4, WEAPON)?;
    let unmapped = first_unmapped_pointer(s, p)?;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    for (field, kind) in fields() {
        match kind {
            Field::Str => follow_name(s, p, field)?,
            Field::Asset(ty) => asset_ptr_at(s, links, ty, p.at(field))?,
            Field::Sound => follow_sound(s, p.at(field))?,
            Field::SurfaceSounds => {
                let n = asset_iw4::size::SURF_TYPE_NUM;
                let entry = asset_iw4::size::SND_ALIAS_CUSTOM;
                if s.begin_body(p.at(field))? {
                    let list = s.alloc_load(4, entry * n)?;
                    for i in 0..n {
                        follow_sound(s, list.at(i * entry))?;
                    }
                }
            }
            Field::Points { count } => {
                let n = s.u16_at(p, count)? as usize;
                s.plain_array(p, field, 4, 8, n)?;
            }
        }
    }
    if let Some(field) = unmapped {
        return Err(ZoneError::UnmappedPointer {
            ty: AssetType::Weapon,
            field,
        });
    }
    s.pop()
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

/// Loads one of CoD Online's own asset types (`type_id` from its asset
/// directory) from its table slot. Returns `Ok(false)` for a type with no
/// loader yet.
pub fn load_codol_asset_at(s: &mut ZoneStream<'_>, type_id: u32, slot: Ptr) -> Result<bool> {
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
            load_weapon_attach(s).map(|()| true)
        }
        _ => Ok(false),
    };
    s.pop()?;
    result
}

/// A weapon attachment: a name and a list of 12-byte overrides (weapon
/// field, kind, value); every inline value is a string, such as
/// `[=] 1.25`, `[r] <w> <w>_reflex` or a sound name.
fn load_weapon_attach(s: &mut ZoneStream<'_>) -> Result<()> {
    const ATTACH: usize = 12;
    const OVERRIDE: usize = 12;
    let p = s.alloc_load(4, ATTACH)?;
    let count = s.u32_at(p, 4)? as usize;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    follow_name(s, p, 0)?;
    if let Some(list) = s.follow_array(p, 8, 4, OVERRIDE, count)? {
        for i in 0..count {
            follow_name(s, list, i * OVERRIDE + 8)?;
        }
    }
    s.pop()
}
