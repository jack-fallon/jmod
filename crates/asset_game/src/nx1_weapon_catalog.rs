use asset_core::{AssetEdge, AssetEdgeReason, AssetNamespace};
use asset_iw4::size::weap_anim;
use fastfile_nx1::{Ptr, ScriptStrings, StreamError, WeaponGeometry, ZonePtr, ZoneStream};
use weapon_iw4::WEAPON_ANIM_SLOTS;

use crate::{CatalogWeapon, Nx1WeaponConversionError, nx1_weapon_body_facts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nx1WeaponAssetKind {
    Model,
    Material,
    Effect,
    Tracer,
}

#[derive(Debug)]
pub enum Nx1WeaponCaptureError {
    Stream(StreamError),
    Body(Nx1WeaponConversionError),
    EmptyName,
    MissingDefinition,
    UnresolvedAsset { kind: Nx1WeaponAssetKind, slot: Ptr },
}

impl From<StreamError> for Nx1WeaponCaptureError {
    fn from(error: StreamError) -> Self {
        Self::Stream(error)
    }
}

#[derive(Clone, Debug)]
pub struct Nx1UnmappedWeaponAnimation {
    pub bank: u8,
    pub source_slot: usize,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Nx1WeaponCapture {
    pub weapon: CatalogWeapon,
    pub view_models: [Option<String>; 16],
    pub world_models: [Option<String>; 16],
    pub unmapped_animations: Vec<Nx1UnmappedWeaponAnimation>,
}

/// Must run inside the weapon callback, before the temporary block is reused.
/// Asset names are resolved by the owning loader's slot/insert-alias catalog,
/// never by dereferencing a nested temporary model after its callback returned.
pub fn capture_nx1_weapon(
    stream: &ZoneStream<'_>,
    geometry: WeaponGeometry,
    strings: ScriptStrings,
    mut asset_name: impl FnMut(Nx1WeaponAssetKind, Ptr) -> Option<String>,
) -> Result<Nx1WeaponCapture, Nx1WeaponCaptureError> {
    let complete = fastfile_nx1::WeaponCompleteValues::read(stream, geometry.header)?;
    let body = geometry
        .definition
        .ok_or(Nx1WeaponCaptureError::MissingDefinition)?;
    let definition = fastfile_nx1::WeaponDefValues::read(stream, body)?;
    let facts =
        nx1_weapon_body_facts(&complete, &definition).map_err(Nx1WeaponCaptureError::Body)?;
    let name = string_slot(stream, geometry.header)?.ok_or(Nx1WeaponCaptureError::EmptyName)?;
    let view_models = model_array(stream, body.at(4), &mut asset_name)?;
    let world_models = model_array(stream, body.at(0x27c), &mut asset_name)?;
    let mut unmapped_animations = Vec::new();
    let sz_xanims = animations(
        stream,
        geometry.header.at(0x10),
        0,
        &mut unmapped_animations,
    )?;
    let mut weapon = CatalogWeapon::with_timers(
        name,
        Some((body.block, body.offset)),
        view_models[0].clone(),
        sz_xanims,
        facts.fire_time_ms,
        facts.raise_time_ms,
        facts.move_speed_scale,
        facts.ads_move_speed_scale,
    );
    weapon.namespace = AssetNamespace::Nx1;
    weapon.facts = facts;
    weapon.alternate_weapon = string_slot(stream, geometry.header.at(0x40))?;
    weapon.display_name_key = string_slot(stream, geometry.header.at(8))?;
    weapon.hand_xmodel = named_asset(
        stream,
        body.at(8),
        Nx1WeaponAssetKind::Model,
        &mut asset_name,
    )?;
    weapon.world_model = world_models[0].clone();
    weapon.rocket_model = named_asset(
        stream,
        body.at(0x284),
        Nx1WeaponAssetKind::Model,
        &mut asset_name,
    )?;
    weapon.projectile_model = named_asset(
        stream,
        body.at(0x4e4),
        Nx1WeaponAssetKind::Model,
        &mut asset_name,
    )?;
    weapon.sz_xanims_right = animations(stream, body.at(0xc), 1, &mut unmapped_animations)?;
    weapon.sz_xanims_left = animations(stream, body.at(0x10), 2, &mut unmapped_animations)?;
    if let Some(tags) = loaded_pointer(stream, geometry.header.at(0xc))? {
        for index in 0..32 {
            let id = stream.u16_at(tags, index * 2)? as usize;
            if id != 0 {
                weapon.hide_tags.push(script_string(stream, strings, id)?);
            }
        }
    }
    weapon.reticle.center_authored = authored(stream, body.at(0x17c))?;
    weapon.reticle.side_authored = authored(stream, body.at(0x180))?;
    weapon.reticle.center_size = stream.i32_at(body, 0x184)?;
    weapon.reticle.side_size = stream.i32_at(body, 0x188)?;
    weapon.reticle.center_material = named_asset(
        stream,
        body.at(0x17c),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.reticle.side_material = named_asset(
        stream,
        body.at(0x180),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.reticle.center_edge = unbound(weapon.reticle.center_authored);
    weapon.reticle.side_edge = unbound(weapon.reticle.side_authored);
    weapon.overlay_material = named_asset(
        stream,
        body.at(0x3b8),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.hud_icon = named_asset(
        stream,
        body.at(0x290),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.pickup_icon = named_asset(
        stream,
        body.at(0x298),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.kill_icon = named_asset(
        stream,
        geometry.header.at(0x4c),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.dpad_icon = named_asset(
        stream,
        geometry.header.at(0x50),
        Nx1WeaponAssetKind::Material,
        &mut asset_name,
    )?;
    weapon.hud_icon_ratio = stream.i32_at(body, 0x294)?;
    weapon.pickup_icon_ratio = stream.i32_at(body, 0x29c)?;
    weapon.dpad_icon_ratio = stream.i32_at(geometry.header, 0x30)?;
    weapon.hud_material_edges.overlay = unbound(weapon.overlay_material.is_some());
    weapon.hud_material_edges.hud_icon = unbound(weapon.hud_icon.is_some());
    weapon.hud_material_edges.pickup_icon = unbound(weapon.pickup_icon.is_some());
    weapon.hud_material_edges.kill_icon = unbound(weapon.kill_icon.is_some());
    weapon.combat_fx.namespace = AssetNamespace::Nx1;
    if definition.fire_type == 1 {
        if ![
            definition.beam_range,
            definition.beam_radius,
            definition.beam_end_radius,
        ]
        .into_iter()
        .all(|value| value.is_finite() && value > 0.0)
        {
            return Err(Nx1WeaponCaptureError::Body(
                Nx1WeaponConversionError::InvalidFloat,
            ));
        }
        weapon.combat_fx.beam = Some(crate::WeaponBeamAssets {
            material_namespace: AssetNamespace::Nx1,
            end_material_namespace: AssetNamespace::Nx1,
            range: definition.beam_range,
            radius: definition.beam_radius,
            end_radius: definition.beam_end_radius,
            material_hint: named_asset(
                stream,
                body.at(0x174),
                Nx1WeaponAssetKind::Material,
                &mut asset_name,
            )?,
            end_material_hint: named_asset(
                stream,
                body.at(0x178),
                Nx1WeaponAssetKind::Material,
                &mut asset_name,
            )?,
            ..Default::default()
        });
    }
    weapon.combat_fx.view_flash = unbound(authored(stream, body.at(0x48))?);
    weapon.combat_fx.world_flash = unbound(authored(stream, body.at(0x4c))?);
    weapon.combat_fx.view_flash_hint = named_asset(
        stream,
        body.at(0x48),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.combat_fx.world_flash_hint = named_asset(
        stream,
        body.at(0x4c),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.combat_fx.view_shell_eject = unbound(authored(stream, body.at(0x164))?);
    weapon.combat_fx.world_shell_eject = unbound(authored(stream, body.at(0x168))?);
    weapon.combat_fx.view_last_shot_eject = unbound(authored(stream, body.at(0x16c))?);
    weapon.combat_fx.world_last_shot_eject = unbound(authored(stream, body.at(0x170))?);
    weapon.combat_fx.tracer = unbound(authored(stream, body.at(0x6ac))?);
    weapon.combat_fx.tracer_hint = named_asset(
        stream,
        body.at(0x6ac),
        Nx1WeaponAssetKind::Tracer,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.combat_fx.explosion = unbound(authored(stream, body.at(0x4ec))?);
    weapon.combat_fx.explosion_hint = named_asset(
        stream,
        body.at(0x4ec),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.proj_trail = named_asset(
        stream,
        body.at(0x524),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.proj_beacon = named_asset(
        stream,
        body.at(0x528),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.proj_ignition = named_asset(
        stream,
        body.at(0x544),
        Nx1WeaponAssetKind::Effect,
        &mut asset_name,
    )?
    .map(|n| format!("nx1/{}", n.trim_start_matches(',')));
    weapon.sounds.proj_explosion = sound_slot(stream, body.at(0x4f4))?;
    weapon.sounds.proj_ignition_sound = sound_slot(stream, body.at(0x548))?;
    weapon.sounds.fire = sound_slot(stream, body.at(0x6c))?;
    weapon.sounds.fire_player = sound_slot(stream, body.at(0x70))?;
    weapon.sounds.fire_player_akimbo = sound_slot(stream, body.at(0x74))?;
    weapon.sounds.fire_loop = sound_slot(stream, body.at(0x80))?;
    weapon.sounds.fire_loop_player = sound_slot(stream, body.at(0x84))?;
    weapon.sounds.fire_stop = sound_slot(stream, body.at(0x88))?;
    weapon.sounds.fire_stop_player = sound_slot(stream, body.at(0x8c))?;
    weapon.sounds.fire_last = sound_slot(stream, body.at(0x90))?;
    weapon.sounds.fire_last_player = sound_slot(stream, body.at(0x94))?;
    weapon.sounds.reload = sound_slot(stream, body.at(0xec))?;
    weapon.sounds.reload_player = sound_slot(stream, body.at(0xf0))?;
    weapon.sounds.reload_empty = sound_slot(stream, body.at(0xf4))?;
    weapon.sounds.reload_empty_player = sound_slot(stream, body.at(0xf8))?;
    weapon.sounds.empty_fire = sound_slot(stream, body.at(0x98))?;
    weapon.sounds.empty_fire_player = sound_slot(stream, body.at(0x9c))?;
    weapon.sounds.pickup = sound_slot(stream, body.at(0x50))?;
    weapon.sounds.pickup_player = sound_slot(stream, body.at(0x54))?;
    weapon.sounds.ammo_pickup = sound_slot(stream, body.at(0x58))?;
    weapon.sounds.ammo_pickup_player = sound_slot(stream, body.at(0x5c))?;
    weapon.sounds.projectile = sound_slot(stream, body.at(0x60))?;
    weapon.sounds.pullback = sound_slot(stream, body.at(0x64))?;
    weapon.sounds.pullback_player = sound_slot(stream, body.at(0x68))?;
    weapon.sounds.melee_swipe = sound_slot(stream, body.at(0xd4))?;
    weapon.sounds.melee_swipe_player = sound_slot(stream, body.at(0xd8))?;
    weapon.sounds.melee_hit = sound_slot(stream, body.at(0xdc))?;
    weapon.sounds.melee_miss = sound_slot(stream, body.at(0xe0))?;
    weapon.sounds.rechamber = sound_slot(stream, body.at(0xe4))?;
    weapon.sounds.rechamber_player = sound_slot(stream, body.at(0xe8))?;
    weapon.sounds.reload_start = sound_slot(stream, body.at(0xfc))?;
    weapon.sounds.reload_start_player = sound_slot(stream, body.at(0x100))?;
    weapon.sounds.reload_end = sound_slot(stream, body.at(0x104))?;
    weapon.sounds.reload_end_player = sound_slot(stream, body.at(0x108))?;
    weapon.sounds.alt_switch = sound_slot(stream, body.at(0x13c))?;
    weapon.sounds.alt_switch_player = sound_slot(stream, body.at(0x140))?;
    weapon.sounds.raise = sound_slot(stream, body.at(0x144))?;
    weapon.sounds.raise_player = sound_slot(stream, body.at(0x148))?;
    weapon.sounds.first_raise = sound_slot(stream, body.at(0x14c))?;
    weapon.sounds.first_raise_player = sound_slot(stream, body.at(0x150))?;
    weapon.sounds.putaway = sound_slot(stream, body.at(0x154))?;
    weapon.sounds.putaway_player = sound_slot(stream, body.at(0x158))?;
    weapon.sounds.notetrack_sound_map =
        script_string_map(stream, strings, body.at(0x18), body.at(0x1c))?;
    weapon.sounds.notetrack_rumble_map =
        script_string_map(stream, strings, body.at(0x20), body.at(0x24))?;
    Ok(Nx1WeaponCapture {
        weapon,
        view_models,
        world_models,
        unmapped_animations,
    })
}

fn authored(stream: &ZoneStream<'_>, slot: Ptr) -> Result<bool, StreamError> {
    Ok(stream.ptr_at(slot, 0)? != ZonePtr::Null)
}

fn unbound<S: asset_core::IndexSpace>(authored: bool) -> AssetEdge<S> {
    if authored {
        AssetEdge::Unresolved(AssetEdgeReason::CatalogMiss)
    } else {
        AssetEdge::Absent
    }
}

fn loaded_pointer(stream: &ZoneStream<'_>, slot: Ptr) -> Result<Option<Ptr>, StreamError> {
    match stream.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(pointer) => Ok(Some(stream.resolve_alias(pointer))),
        _ => Err(StreamError::MissingGeometry),
    }
}

fn string_slot(stream: &ZoneStream<'_>, slot: Ptr) -> Result<Option<String>, StreamError> {
    loaded_pointer(stream, slot)?
        .map(|pointer| stream.cstr(pointer).map(str::to_owned))
        .transpose()
        .map(|name| name.filter(|name| !name.is_empty()))
}

fn sound_slot(stream: &ZoneStream<'_>, slot: Ptr) -> Result<Option<String>, StreamError> {
    loaded_pointer(stream, slot)?
        .map(|pointer| string_slot(stream, pointer))
        .transpose()
        .map(Option::flatten)
}

fn named_asset(
    stream: &ZoneStream<'_>,
    slot: Ptr,
    kind: Nx1WeaponAssetKind,
    asset_name: &mut impl FnMut(Nx1WeaponAssetKind, Ptr) -> Option<String>,
) -> Result<Option<String>, Nx1WeaponCaptureError> {
    if !authored(stream, slot)? {
        return Ok(None);
    }
    asset_name(kind, slot)
        .map(Some)
        .ok_or(Nx1WeaponCaptureError::UnresolvedAsset { kind, slot })
}

fn model_array(
    stream: &ZoneStream<'_>,
    slot: Ptr,
    asset_name: &mut impl FnMut(Nx1WeaponAssetKind, Ptr) -> Option<String>,
) -> Result<[Option<String>; 16], Nx1WeaponCaptureError> {
    let mut names = [const { None }; 16];
    if let Some(array) = loaded_pointer(stream, slot)? {
        for (index, name) in names.iter_mut().enumerate() {
            *name = named_asset(
                stream,
                array.at(index * 4),
                Nx1WeaponAssetKind::Model,
                asset_name,
            )?;
        }
    }
    Ok(names)
}

fn script_string(
    stream: &ZoneStream<'_>,
    strings: ScriptStrings,
    id: usize,
) -> Result<String, StreamError> {
    if id >= strings.count {
        return Err(StreamError::ElementIndex {
            index: id,
            count: strings.count,
        });
    }
    let array = strings.array.ok_or(StreamError::MissingGeometry)?;
    string_slot(stream, array.at(id * 4))?.ok_or(StreamError::MissingGeometry)
}

fn script_string_map(
    stream: &ZoneStream<'_>,
    strings: ScriptStrings,
    keys: Ptr,
    values: Ptr,
) -> Result<Vec<(String, String)>, StreamError> {
    let (Some(keys), Some(values)) = (
        loaded_pointer(stream, keys)?,
        loaded_pointer(stream, values)?,
    ) else {
        return Ok(Vec::new());
    };
    let mut map = Vec::new();
    for index in 0..16 {
        let key = stream.u16_at(keys, index * 2)? as usize;
        if key == 0 {
            break;
        }
        let key = script_string(stream, strings, key)?;
        let value = stream.u16_at(values, index * 2)? as usize;
        let value = if value == 0 {
            key.clone()
        } else {
            script_string(stream, strings, value)?
        };
        map.push((key, value));
    }
    Ok(map)
}

fn animations(
    stream: &ZoneStream<'_>,
    slot: Ptr,
    bank: u8,
    unmapped: &mut Vec<Nx1UnmappedWeaponAnimation>,
) -> Result<[Option<String>; WEAPON_ANIM_SLOTS], StreamError> {
    let mut names = [const { None }; WEAPON_ANIM_SLOTS];
    if let Some(array) = loaded_pointer(stream, slot)? {
        for source_slot in 0..47 {
            let name = string_slot(stream, array.at(source_slot * 4))?;
            let target = match source_slot {
                0..=34 => Some(source_slot),
                44 => Some(weap_anim::ADS_UP),
                45 => Some(weap_anim::ADS_DOWN),
                _ => None,
            };
            if let Some(target) = target {
                names[target] = name
            } else if let Some(name) = name {
                unmapped.push(Nx1UnmappedWeaponAnimation {
                    bank,
                    source_slot,
                    name,
                })
            }
        }
    }
    Ok(names)
}
