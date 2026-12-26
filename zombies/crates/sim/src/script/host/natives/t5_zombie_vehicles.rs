//! The zombies maps' vehicles: Shangri-La's minecart and waterslide, Call of
//! the Dead's ziplines, Moon's movers. None is driven; each runs down a chain
//! of the map's `info_vehicle_node`s (`t5_mp_vehpath`) carrying what is
//! linked to it.

use bevy_ecs::prelude::{Resource, World};
use std::collections::BTreeMap;

use super::super::args::{arg, float, optional, string, vector};
use super::engine::entity_id;
use super::t5_mp_vehpath as path;
use crate::script::runtime::raise;
use crate::script::{Namespace, NativeRegistry, RoundScript, Value};

const MPH: f32 = 17.6;
/// What `setspeed` and `resumespeed` change by without a rate, in miles an
/// hour a second.
const DEFAULT_RATE: f32 = 50.0;
/// `setspeedimmediate`: done within a frame.
const AT_ONCE: f32 = 1.0e6;

/// The speed a script set on each vehicle and how fast it takes it, kept
/// over the paths it is put on.
#[derive(Resource, Default)]
struct ScriptSpeeds(BTreeMap<u64, (f32, f32)>);

/// What Black Ops fills in on a vehicle from its vehicle file and the maps'
/// scripts read: here every one is unarmed, unkillable and nobody's.
fn fill_in(runtime: &mut RoundScript, id: u64) {
    for (field, value) in [
        ("vteam", Value::string("neutral")),
        ("vehicletype", Value::string("misc_freefall")),
        ("healthdefault", Value::Int(-1)),
        ("isphysicsvehicle", Value::Int(0)),
    ] {
        if runtime.object_field(id, field) == Value::Undefined {
            runtime.set_object_field(id, field, value);
        }
    }
}

/// The map's own vehicles are filled in before its scripts first run.
fn fill_in_map(world: &mut World) {
    #[derive(Resource)]
    struct FilledIn;
    if world.contains_resource::<FilledIn>() {
        return;
    }
    world.insert_resource(FilledIn);
    let mut runtime = world.resource_mut::<RoundScript>();
    let vehicles: Vec<u64> = runtime
        .entities
        .iter()
        .filter(|(_, entity)| entity.classname.starts_with("script_vehicle"))
        .map(|(id, _)| *id)
        .collect();
    for id in vehicles {
        fill_in(&mut runtime, id);
    }
}

fn speeds(world: &mut World) -> &mut BTreeMap<u64, (f32, f32)> {
    &mut world
        .get_resource_or_insert_with(ScriptSpeeds::default)
        .into_inner()
        .0
}

fn set_speed(world: &mut World, vehicle: u64, speed: f32, rate: f32) {
    speeds(world).insert(vehicle, (speed, rate));
    path::set_path_speed(world, vehicle, speed, rate);
}

fn place(world: &mut World, id: u64, origin: [f32; 3], angles: [f32; 3]) {
    let mut runtime = world.resource_mut::<RoundScript>();
    runtime.set_object_field(id, "origin", Value::Vector(origin));
    runtime.set_object_field(id, "angles", Value::Vector(angles));
}

/// A frame of every vehicle on its way.
fn drive(world: &mut World) {
    for id in path::running(world) {
        let runtime = world.resource::<RoundScript>();
        // Multiplayer's helicopters fly their own frame.
        if runtime.vehicles.contains_key(&id) {
            continue;
        }
        if !runtime.live(&id) {
            path::forget(world, id);
            speeds(world).remove(&id);
            continue;
        }
        let Some(frame) = path::frame(world, id) else {
            continue;
        };
        place(world, id, frame.origin, frame.angles);
        for node in frame.reached {
            raise(
                world,
                Value::Object(id),
                "reached_node",
                vec![Value::Object(node)],
            );
        }
        if frame.ended {
            raise(world, Value::Object(id), "reached_end_node", Vec::new());
        }
    }
}

pub(crate) fn register(registry: &mut NativeRegistry) {
    use Namespace::{Function, Method};
    registry.on_tick(fill_in_map);
    registry.on_tick(drive);
    // `spawnvehicle(model, targetname, vehicletype, origin, angles)`.
    registry.register(Function, "spawnvehicle", |world, _, args| {
        let model = string(args, 0)?;
        let targetname = string(args, 1)?;
        let vehicle_type = string(args, 2)?;
        let (origin, angles) = (vector(args, 3)?, vector(args, 4)?);
        let spawned = super::super::vehicles::spawn_vehicle(
            world,
            "script_vehicle",
            origin,
            angles,
            &model,
            None,
        )?;
        if let Value::Object(id) = spawned {
            let mut runtime = world.resource_mut::<RoundScript>();
            runtime.set_object_field(id, "targetname", Value::string(&targetname));
            runtime.set_object_field(id, "vehicletype", Value::string(&vehicle_type));
            fill_in(&mut runtime, id);
        }
        Ok(spawned)
    });
    registry.register(Method, "attachpath", |world, receiver, args| {
        let id = entity_id(world, receiver)?;
        let node = entity_id(world, arg(args, 0)?)?;
        path::attach(world, id, node)?;
        if let Some(&(speed, rate)) = speeds(world).get(&id) {
            path::set_path_speed(world, id, speed, rate);
        }
        if let Some((origin, angles)) = path::standing(world, id) {
            place(world, id, origin, angles);
        }
        Ok(Value::Undefined)
    });
    registry.register(Method, "startpath", |world, receiver, _| {
        let id = entity_id(world, receiver)?;
        path::start(world, id)?;
        Ok(Value::Undefined)
    });
    // `setspeed(speed, [accel, [decel]])`, in miles an hour.
    registry.register(Method, "setspeed", |world, receiver, args| {
        let id = entity_id(world, receiver)?;
        let speed = float(args, 0)?.max(0.0) * MPH;
        let accel = optional(args, 1, float)?.unwrap_or(DEFAULT_RATE);
        let decel = optional(args, 2, float)?.unwrap_or(accel);
        let slower = speed < path::speed(world, id);
        set_speed(world, id, speed, if slower { decel } else { accel } * MPH);
        Ok(Value::Undefined)
    });
    registry.register(Method, "setspeedimmediate", |world, receiver, args| {
        let id = entity_id(world, receiver)?;
        let speed = float(args, 0)?.max(0.0) * MPH;
        set_speed(world, id, speed, AT_ONCE);
        Ok(Value::Undefined)
    });
    registry.register(Method, "resumespeed", |world, receiver, args| {
        let id = entity_id(world, receiver)?;
        let rate = optional(args, 0, float)?.unwrap_or(DEFAULT_RATE) * MPH;
        speeds(world).remove(&id);
        path::resume_path_speed(world, id, rate);
        Ok(Value::Undefined)
    });
    registry.register(Method, "getspeed", |world, receiver, _| {
        let id = entity_id(world, receiver)?;
        Ok(Value::Float(path::speed(world, id)))
    });
    registry.register(Method, "getspeedmph", |world, receiver, _| {
        let id = entity_id(world, receiver)?;
        Ok(Value::Float(path::speed(world, id) / MPH))
    });
    // No physics drives these: no brake, engine or top speed of their own.
    for name in ["setbrake", "setenginevolume", "setvehmaxspeed"] {
        registry.register(Method, name, |_, _, _| Ok(Value::Undefined));
    }
    // `isgodmode(player)`: whether the player takes no damage.
    registry.register(Function, "isgodmode", |world, _, args| {
        let client = super::player::player(world, arg(args, 0)?)?;
        let runtime = world.resource::<RoundScript>();
        let on = runtime
            .players
            .get(&client)
            .is_some_and(|slot| slot.invulnerable);
        Ok(Value::Int(on.into()))
    });
    // How far the client draws, which the runtime decides by itself.
    registry.register(Function, "setculldist", |_, _, _| Ok(Value::Undefined));
}
