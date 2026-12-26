//! What the later Black Ops zombies maps (Verrückt to Moon) call beyond Kino
//! der Toten's scripts: Moon's gravity, the zipline's and the hacker's
//! weapon holds, thrown grenades by name, path links that open and close.

use bevy_ecs::prelude::World;

use super::super::args::{arg, float, int, optional, string, vector};
use super::engine::entity_id;
use crate::ClientId;
use crate::frame::FrameWorld;
use crate::script::{Namespace, NativeRegistry, RoundScript, Value};
use game_api::movement::ScriptFlag;

/// A grenade thrown by name without a fuse goes off after this long.
const DEFAULT_FUSE_MS: i32 = 3000;

fn client(world: &mut World, receiver: &Value) -> Result<ClientId, String> {
    super::player::player(world, receiver).map(ClientId)
}

fn hold(world: &mut World, receiver: &Value, flag: ScriptFlag, on: bool) -> Result<Value, String> {
    let id = client(world, receiver)?;
    crate::game_move::set_script_flag(&mut FrameWorld::from_world(world), id, flag, on);
    Ok(Value::Undefined)
}

fn set_gravity(world: &mut World, receiver: &Value, gravity: Option<i32>) -> Result<Value, String> {
    let id = client(world, receiver)?;
    if let Some(slot) = world.resource_mut::<RoundScript>().players.get_mut(&id.0) {
        slot.gravity = gravity;
    }
    Ok(Value::Undefined)
}

pub(crate) fn register(registry: &mut NativeRegistry) {
    use Namespace::{Function, Method};
    registry.register(Method, "disableweaponfire", |world, receiver, _| {
        hold(world, receiver, ScriptFlag::FireDisabled, true)
    });
    registry.register(Method, "enableweaponfire", |world, receiver, _| {
        hold(world, receiver, ScriptFlag::FireDisabled, false)
    });
    registry.register(Method, "disableweaponreload", |world, receiver, _| {
        hold(world, receiver, ScriptFlag::ReloadDisabled, true)
    });
    registry.register(Method, "enableweaponreload", |world, receiver, _| {
        hold(world, receiver, ScriptFlag::ReloadDisabled, false)
    });
    for name in ["setlowready", "setloweredweapon"] {
        registry.register(Method, name, |world, receiver, args| {
            let low = int(args, 0)? != 0;
            hold(world, receiver, ScriptFlag::LowReady, low)
        });
    }
    registry.register(Method, "issprinting", |world, receiver, _| {
        let id = client(world, receiver)?;
        let sprinting = FrameWorld::from_world(world)
            .player(id)
            .is_some_and(|ps| ps.move_player(id.0 as i32, false).sprinting);
        Ok(Value::Int(sprinting.into()))
    });
    // `playerlinkto` puts the player on what it links them to: Ascension
    // starts them on the ground, far under the lander they ride down on.
    // `playerlinktodelta` is the one that keeps where they stood.
    registry.register(Method, "playerlinkto", |world, receiver, args| {
        let id = client(world, receiver)?;
        let parent = entity_id(world, arg(args, 0)?)?;
        let tag = match args.get(1) {
            None | Some(Value::Undefined) => None,
            Some(_) => Some(string(args, 1)?),
        }
        .filter(|tag| !tag.is_empty());
        let (origin, _) = super::super::players::link_parent_pose(world, parent, tag.as_deref());
        if let Some(ps) = FrameWorld::from_world(world).player_mut(id) {
            ps.origin = origin;
        }
        super::player::link_to(world, receiver, args, super::super::players::LinkView::Free)
    });
    // `getnormalizedmovement()`: how the player pushes the stick, forward
    // and to the right, told from how they move across their view.
    registry.register(Method, "getnormalizedmovement", |world, receiver, _| {
        let id = client(world, receiver)?;
        let push = FrameWorld::from_world(world).player(id).map(|ps| {
            let (sin, cos) = ps.viewangles[1].to_radians().sin_cos();
            let [x, y, _] = ps.velocity;
            let full = (ps.speed as f32).max(1.0);
            let share = |speed: f32| (speed / full).clamp(-1.0, 1.0);
            [share(x * cos + y * sin), share(x * sin - y * cos), 0.0]
        });
        Ok(Value::Vector(push.unwrap_or_default()))
    });
    // Whether another entity fits in this frame's snapshot.
    registry.register(Function, "oktospawn", |_, _, _| Ok(Value::Int(1)));
    // `setplayergravity(units)`: that player's own, over `bg_gravity`, until
    // `clearplayergravity`.
    registry.register(Method, "setplayergravity", |world, receiver, args| {
        let gravity = float(args, 0)? as i32;
        set_gravity(world, receiver, Some(gravity))
    });
    registry.register(Method, "clearplayergravity", |world, receiver, _| {
        set_gravity(world, receiver, None)
    });
    // `updateweaponoptions(weapon, options)`: a held weapon's options word,
    // its camouflage among them.
    registry.register(Method, "updateweaponoptions", |world, receiver, args| {
        let id = client(world, receiver)?;
        let name = string(args, 0)?;
        let options = int(args, 1)?;
        let mut frame = FrameWorld::from_world(world);
        let weapon = crate::script_player::weapon_named(&frame, &name)?;
        let camouflage = (options & 63) as u8;
        crate::script_player::set_weapon_model(&mut frame, id, weapon, camouflage);
        crate::script_player::set_weapon_options(&mut frame, id, weapon, options);
        Ok(Value::Undefined)
    });
    registry.register(Function, "linknodes", |world, _, args| {
        super::t6::entity::edit_link(world, args, true)
    });
    registry.register(Function, "unlinknodes", |world, _, args| {
        super::t6::entity::edit_link(world, args, false)
    });
    registry.register(Method, "magicgrenadetype", magic_grenade);
    registry.register(Method, "playrumblelooponentity", |world, receiver, args| {
        // Rumbles play once here; a looping one is felt for its own length.
        super::super::rumble::play_on_entity(world, receiver, args)
    });
    // Seen or heard by the player alone, and not drawn here: water running
    // down or dropped on the screen, the name and warning over Moon's
    // astronaut, Moon's floating debris and slow grenades, the shrunken
    // zombie's client half (its small model is the script's own), and the
    // rope of Shangri-La's hanged explorers, which no script makes.
    for name in [
        "setwatersheeting",
        "setwaterdrops",
        "sethudwarningtype",
        "setzombiename",
        "setentgravitytrajectory",
        "setzombieshrink",
    ] {
        registry.register(Method, name, |_, _, _| Ok(Value::Undefined));
    }
    for name in ["zerogravityvolumeon", "zerogravityvolumeoff", "deleterope"] {
        registry.register(Function, name, |_, _, _| Ok(Value::Undefined));
    }
}

/// `thrower magicgrenadetype(weapon, origin, velocity, [fuse seconds])`: a
/// player's or an actor's grenade of any kind, already in the air.
fn magic_grenade(world: &mut World, receiver: &Value, args: &[Value]) -> Result<Value, String> {
    let thrower = super::engine::entity_id(world, receiver)?;
    let owner = world.resource::<RoundScript>().player_client(thrower);
    let name = string(args, 0)?;
    let weapon = crate::script_player::weapon_named(&FrameWorld::from_world(world), &name)?;
    let origin = vector(args, 1)?;
    let velocity = vector(args, 2)?;
    let fuse_ms = optional(args, 3, float)?.map_or(DEFAULT_FUSE_MS, |s| (s * 1000.0) as i32);
    let tick = world.resource::<crate::step::StepRequest>().tick;
    let projectile = crate::game_fire::spawn_game_grenade(
        &mut FrameWorld::from_world(world),
        owner.map_or(game_api::movement::ENTITY_WORLD, |client| client as i32),
        weapon,
        tick,
        origin,
        velocity,
        fuse_ms,
    )
    .ok_or_else(|| format!("MagicGrenadeType could not throw {name}"))?;
    let object = super::super::weapons::adopt(world, &projectile, "grenade")?;
    let model = format!("{}{}", crate::WEAPON_MODEL_PREFIX, projectile.weapon);
    let mut runtime = world.resource_mut::<RoundScript>();
    if let Some(entity) = runtime.entities.get_mut(&object) {
        entity.missile_owner = Some(thrower);
    }
    for (field, value) in [
        ("nativename", &name),
        ("weaponname", &name),
        ("weaponmodel", &model),
    ] {
        runtime.set_object_field(object, field, Value::string(value));
    }
    // Moon's scripts watch every thrown grenade through this notify.
    if owner.is_some() {
        crate::script::runtime::raise(
            world,
            receiver.clone(),
            "grenade_fire",
            vec![Value::Object(object), Value::string(&name)],
        );
    }
    Ok(Value::Object(object))
}
