//! Puts the Zombies mode on a map made for it.

use sim::zombies_map::{Piece, Rules, ZombieMap};

/// The map's plan with its moving pieces matched to what was loaded.
pub(crate) fn prepare(zone: &str, world: &assets::PreparedWorld, clip: Option<&assets::ClipCollision>) -> Result<ZombieMap, String> {
    let mut map = world
        .zombies_text
        .as_deref()
        .and_then(ZombieMap::parse)
        .ok_or_else(|| format!("{zone} is not a Zombies map"))?;
    map.name = zone.rsplit(':').next().unwrap_or(zone).to_owned();
    if let Some(clip) = clip {
        for zone in &mut map.zones {
            zone.boxes = zone
                .cmodels
                .iter()
                .filter_map(|(c, at)| Some((clip.cmodels.get(*c as usize)?, at)))
                .map(|(c, at)| (std::array::from_fn(|i| c.mins[i] + at[i]), std::array::from_fn(|i| c.maxs[i] + at[i])))
                .collect();
        }
    }
    if let Some(clip) = clip {
        for gate in map.gateways.iter_mut().flat_map(|g| g.all.iter_mut()) {
            let at = gate.mouth.origin;
            gate.bounds = clip.cmodels.get(gate.mouth.cmodel as usize).map(|c| {
                (std::array::from_fn(|i| c.mins[i] + at[i]), std::array::from_fn(|i| c.maxs[i] + at[i]))
            });
        }
        for pad in map.outpost.iter_mut().flat_map(|o| o.pads.iter_mut()) {
            let at = pad.hold.origin;
            pad.bounds = clip.cmodels.get(pad.hold.cmodel as usize).map(|c| {
                (std::array::from_fn(|i| c.mins[i] + at[i]), std::array::from_fn(|i| c.maxs[i] + at[i]))
            });
        }
        let outpost = map.outpost.iter_mut().flat_map(|o| {
            o.flingers.iter_mut().map(|f| &mut f.over).chain(std::iter::once(&mut o.wilds))
        });
        let cart = map.minecart.iter_mut().map(|c| &mut c.inside);
        let coast = map.coast.iter_mut().flat_map(|c| c.volumes_mut()).chain(cart);
        let coast = coast.chain(map.diggers.iter_mut().flat_map(|d| d.volumes_mut()));
        let coast = coast.chain(map.hazards.iter_mut().flat_map(|h| h.volumes_mut()));
        for volume in map.shrine.iter_mut().flat_map(|s| s.volumes_mut()).chain(outpost).chain(coast).chain(map.secrets.volumes_mut()).chain(map.second.volumes_mut()) {
            let at = volume.brush.origin;
            volume.bounds = clip.cmodels.get(volume.brush.cmodel as usize).map(|c| {
                (std::array::from_fn(|i| c.mins[i] + at[i]), std::array::from_fn(|i| c.maxs[i] + at[i]))
            });
        }
        for lift in &mut map.lifts {
            let at = lift.hold.origin;
            lift.bounds = clip.cmodels.get(lift.hold.cmodel as usize).filter(|_| lift.hold.cmodel != 0).map(|c| {
                (
                    std::array::from_fn(|i| (c.mins[i] + c.maxs[i]) * 0.5 + at[i]),
                    std::array::from_fn(|i| (c.maxs[i] - c.mins[i]) * 0.5),
                )
            });
        }
        for trap in &mut map.traps {
            trap.bounds = clip.cmodels.get(trap.cmodel as usize).map(|c| {
                (std::array::from_fn(|i| c.mins[i] + trap.origin[i]), std::array::from_fn(|i| c.maxs[i] + trap.origin[i]))
            });
        }
    }
    let mut missing = 0;
    for piece in map.pieces_mut() {
        piece.ordinal = find(world, piece);
        missing += usize::from(piece.ordinal.is_none());
    }
    diag::info!(
        Sim,
        "zombies: {zone} plays by {:?} rules in {} zones ({} links)",
        map.rules,
        map.zones.len(),
        map.links.len()
    );
    diag::info!(
        Sim,
        "zombies: {zone} has {} starts, {} spawners, {} windows, {} doors, {} wall guns, {} perks, {} boxes, {} switches; {missing} pieces not found",
        map.starts.len(),
        map.spawners.len(),
        map.windows.len(),
        map.doors.len(),
        map.guns.len(),
        map.perks.len(),
        map.chests.len(),
        map.switches.len()
    );
    if let Some((start, _)) = map.starts.first() {
        let zone = map.zone_at(*start).map_or("none", |z| map.zones[z].name.as_str());
        diag::info!(Sim, "zombies: players start in zone {zone}");
    }
    Ok(map)
}

fn find(world: &assets::PreparedWorld, piece: &Piece) -> Option<u32> {
    if piece.cmodel != 0 {
        return world
            .script_brush_models
            .iter()
            .find(|b| b.cmodel_handle == piece.cmodel)
            .map(|b| b.source_ordinal);
    }
    let at = bevy::math::Vec3::from(piece.origin);
    let [pitch, yaw, roll] = piece.angles.map(f32::to_radians);
    let turned = bevy::math::Quat::from_euler(bevy::math::EulerRot::ZYX, yaw, pitch, roll);
    world
        .script_model_instances
        .iter()
        .filter(|m| m.current_model.0 == piece.model)
        .filter(|m| m.transform.translation.distance(at) < 1.0)
        // Two may stand back to back in one place, as the doors of Origins.
        .map(|m| (m.transform.translation.distance(at).round() + m.transform.rotation.angle_between(turned), m))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, m)| m.id.source_ordinal())
}

pub(crate) fn install(
    world: &mut sim::SimWorld,
    map: ZombieMap,
    weapons: &assets::WeaponRegistry,
) -> Result<(), String> {
    let game = match map.rules {
        Rules::CodOnline => assets::AssetNamespace::Codol,
        Rules::BlackOps => assets::AssetNamespace::T5,
        Rules::BlackOps2 => assets::AssetNamespace::T6,
    };
    let guns: Vec<(String, u32)> = (1..weapons.script_names_table().len() as u32)
        .filter(|&id| weapons.identity_namespace_of(id) == Some(game))
        .map(|id| (weapons.name_of(id).to_owned(), id))
        .filter(|(name, _)| {
            name.ends_with("_zm")
                || map.rules.black_ops_2()
                || name.starts_with("zombie_")
                || matches!(name.as_str(), "stielhandgranate" | "mine_bouncing_betty" | "kar98k_scoped_zombie")
        })
        .collect();
    let names: Vec<&str> = guns.iter().map(|(name, _)| name.trim_end_matches("_zm")).collect();
    diag::info!(Sim, "zombies: {} Zombies weapons loaded: {}", guns.len(), names.join(" "));
    if map.rules.black_ops() {
        world.set_zombies_character(assets::sandbox::skins::zombies_character());
        for name in ["m1911_zm", "m1911_upgraded_zm", "ray_gun_zm", "mp40_zm", "rottweil72_zm", "l96a1_zm", "zombie_perk_bottle_jugg", "zombie_knuckle_crack", "frag_grenade_zm", "stielhandgranate", "sticky_grenade_zm", "crossbow_explosive_zm", "explosive_bolt_zm", "sniper_explosive_zm", "sniper_explosive_bolt_zm", "humangun_zm", "shrink_ray_zm", "freezegun_zm", "tesla_gun_zm", "minigun_zm"] {
            let Some(f) = weapons.own_zombies_facts(game, name) else {
                diag::info!(Sim, "zombies: {name} is not loaded");
                continue;
            };
            diag::info!(
                Sim,
                "zombies: {name} {}-{} damage, x{:?} to the head, {} shots, {} ms, {}/{} rounds, blast {}-{} in {}, raise {}, flies {}, fuse {}, {}{}{}",
                f.damage, f.min_damage, f.location_damage_mult.map(|m| m[2]), f.shots_per_fire, f.fire_time_ms,
                f.clip_size, f.max_ammo, f.explosion_inner_damage, f.explosion_outer_damage, f.explosion_radius, f.raise_time_ms,
                f.projectile_speed, f.fuse_time_ms,
                if f.stick_to_players { "sticks, " } else { "" },
                if f.proj_impact_explode { "bursts, " } else { "" },
                guns.iter()
                    .find(|(gun, _)| gun == name)
                    .and_then(|(_, id)| weapons.combat_fx_of(*id)?.explosion_present())
                    .map_or("no explosion of its own", |fx| fx.name)
            );
        }
    }
    let refused: Vec<String> = guns
        .iter()
        .filter_map(|(name, id)| weapons.configuration_admission(*id).err().map(|why| format!("{name} ({why:?})")))
        .collect();
    if !refused.is_empty() {
        diag::warn!(Sim, "zombies: {} guns cannot be handed out: {}", refused.len(), refused.join(", "));
    }
    world
        .install_zombies(map, guns)
        .map_err(|e| format!("Zombies: no room for the map's moving pieces: {e:?}"))
}
