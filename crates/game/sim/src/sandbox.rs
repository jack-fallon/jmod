//! Sandbox props: models a player spawns where they look. Each prop is a
//! script mover for the renderer and a box brush (a cmodel the map built
//! for its definition) for movement, bullets and projectiles.

use crate::bullet_collision::{
    AuthorityModelOwner, EntityCollisionEpoch, EntityCollisionTraceGeom, LinkedBrushCollisionBrush,
    MASK_PLAYER_SOLID,
};
use crate::frame::FrameWorld;
use crate::match_state::ClientLifecycle;
use crate::world::{ClientId, Tick};

pub const PROP_MODEL_KIND: u32 = 5;

/// The class a Sandbox player spawns with: nothing in hand, nothing equipped.
/// Players arm themselves from the spawn menu; NPCs keep their own classes.
pub const UNARMED_CLASS: crate::ClassId = crate::ClassId(0x7fff_0000);

pub fn unarmed_class() -> crate::ClassDef {
    crate::ClassDef {
        id: UNARMED_CLASS,
        revision: 1,
        primary: 0,
        secondary: 0,
        primary_attachments: [0; 4],
        secondary_attachments: [0; 4],
        lethal: 0,
        tactical: 0,
        equipment: 0,
        perks: [0; 4],
        extra_offhand: crate::ExtraOffhand::None,
        camos: [0; 2],
        streaks: [gamemode_iw4::killstreaks::NO_STREAK_TAG; 3],
        deathstreak: String::new(),
        locked: false,
    }
}

/// Props a match keeps at once; the oldest a player spawned goes when a new
/// one would pass it.
pub const MAX_PROPS: usize = 512;

/// Owner of the props a sandbox map places: no player's undo or clear
/// reaches them.
pub const MAP_OWNER: ClientId = ClientId(u32::MAX);

/// How far a player can reach to place a prop.
const REACH: f32 = 1024.0;
const HAND_REACH: f32 = 128.0;

/// One spawnable model: its name and local bounds, and the cmodel whose
/// single brush is that box.
#[derive(Clone, Debug, PartialEq)]
pub struct SandboxPropDef {
    pub name: String,
    pub cmodel: u32,
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandboxProp {
    pub id: u32,
    pub def: u16,
    pub owner: ClientId,
    pub origin: [f32; 3],
    pub yaw: f32,
    /// Tilt, as IW4 angles (pitch down-positive, roll right-side-down), set
    /// by turning a held prop with the physics gun.
    pub pitch: f32,
    pub roll: f32,
    /// Size: an index into [`PROP_SCALES`] ([`PROP_SCALE_ONE`] is as made).
    pub scale: u8,
    /// Held still where it is: no gravity until the physics gun's reload
    /// unfreezes it or it is grabbed. Map props start frozen.
    pub frozen: bool,
    /// Who is holding it with the physics gun (drawn as a beam).
    pub held_by: Option<ClientId>,
    /// Authority only (not on the wire): falling / thrown velocity, and
    /// whether it has come to rest on something.
    pub velocity: [f32; 3],
    pub resting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SandboxOp {
    SpawnProp(u16),
    Undo,
    Clear,
    CarePackage,
    /// Put every weapon (and the physics gun) away: empty hands.
    Unarm,
    /// Put weapons away and take out the physics gun.
    Physgun,
    /// Push the carried prop away (positive) or pull it in (negative), in
    /// steps of [`CARRY_STEP`].
    Carry(i8),
    /// Turn the carried prop (Gmod's use key + mouse): `yaw` about the world's
    /// up, `pitch` about the holder's right, in tenths of a degree; `snap`
    /// puts its angles on 45 degree steps (Gmod's walk key held too).
    Rotate { yaw: i16, pitch: i16, snap: bool },
    /// Grow (positive) or shrink the carried prop by steps of
    /// [`PROP_SCALES`].
    Resize(i8),
    /// Ask the host for NPCs: the host's bots answer, whoever asked.
    Npc(NpcOp),
    /// Wear another soldier model ([`SandboxSkin`]); a zero body goes back
    /// to the team's.
    Skin(SandboxSkin),
    /// Give a weapon into a loadout slot: [`GIVE_PRIMARY`] or
    /// [`GIVE_SECONDARY`] replaces that gun (or adds it when the slot is
    /// empty) and takes it out, the spawn menu's right-click choice.
    Give { weapon: u32, slot: u8 },
    /// Hand over a killstreak, by its `wire_tag`, ready to call in.
    Streak(u8),
    /// Testing a Zombies match: points, rounds, open doors, power-ups.
    Zombies(crate::ZombiesCheat),
    /// End the match now (Leave Game after a kill): the same intermission,
    /// final killcam and exit as a score-limit end. Host only.
    EndMatch,
}

pub const GIVE_PRIMARY: u8 = 1;
pub const GIVE_SECONDARY: u8 = 2;
/// It joins them, however many they are (Mule Kick).
pub(crate) const GIVE_ANOTHER: u8 = 3;

/// A player's chosen soldier: model names as [`skin_name_hash`]es, which the
/// renderer looks up in the map's soldier models. `head` 0 picks the head
/// that goes with the body, [`SKIN_NO_HEAD`] wears none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SandboxSkin {
    pub body: u32,
    pub head: u32,
}

pub const SKIN_NO_HEAD: u32 = 1;

/// FNV-1a of a model name, never 0 or [`SKIN_NO_HEAD`].
pub fn skin_name_hash(name: &str) -> u32 {
    let hash = name.bytes().fold(0x811c_9dc5u32, |hash, byte| {
        (hash ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0193)
    });
    hash.max(2)
}

/// What a player asks of the NPCs from the spawn menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcOp {
    Add(u8),
    Dummy(u8),
    Hold(bool),
    /// Every NPC to just in front of the asker.
    BringHere,
}

/// An NPC request the authority took, for the host's bots to carry out:
/// numbered so the host reads each once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandboxNpcRequest {
    pub seq: u32,
    pub client: ClientId,
    pub op: NpcOp,
    /// In front of the asker, facing them, when it was asked.
    pub at: [f32; 3],
    pub yaw: f32,
}

/// How many NPC requests the authority keeps for the host to read.
const NPC_LOG: usize = 32;

/// Sizes a prop can take, smallest first. Each prop model has a collision
/// box per size, consecutive from its definition's `cmodel` (the clip map
/// builds them in this order: `assets::sandbox::props::PROP_SCALES`).
pub const PROP_SCALES: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0];
pub const PROP_SCALE_ONE: u8 = 3;

/// A prop a player is carrying by hand or with the physics gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grab {
    pub client: ClientId,
    pub prop: u32,
    pub by_hand: bool,
    pub distance: f32,
    /// Prop origin minus the point on the aim ray it was caught at, in the
    /// prop's own turned and sized frame: the grip stays on the same spot of
    /// the prop as it turns or grows.
    pub offset: [f32; 3],
    /// The turn the use key + mouse have built up, before any 45 degree snap
    /// (a quaternion, x y z w).
    pub turn: [f32; 4],
    /// How fast the held prop is moving: what it is thrown with when let go.
    pub velocity: [f32; 3],
}

/// Degrees one press of reload turns a carried prop.
const ROTATE_STEP: f32 = 45.0;

/// How far one wheel notch moves a carried prop, and how close it may come.
pub const CARRY_STEP: f32 = 24.0;
const CARRY_MIN: f32 = 48.0;
/// How far short of a wall a carried prop is held.
const CARRY_CLEARANCE: f32 = 8.0;
/// Units/s² a loose prop falls with (MW2's g_gravity).
const PROP_GRAVITY: f32 = 800.0;
/// Fastest a prop moves, thrown or falling.
const PROP_MAX_SPEED: f32 = 2500.0;
/// A loose prop below this has fallen out of the map and is removed.
const PROP_KILL_Z: f32 = -32768.0;

pub fn prop_model_source(id: u32) -> u32 {
    crate::killstreaks::model_source(PROP_MODEL_KIND, id)
}

fn model_id(id: u32) -> crate::ScriptModelId {
    crate::ScriptModelId::from_wire(prop_model_source(id))
}

pub(crate) fn apply(world: &mut FrameWorld, tick: Tick, id: ClientId, op: SandboxOp) {
    match op {
        SandboxOp::SpawnProp(def) => spawn_prop(world, id, def),
        // Only means something in a Zombies match (`step`).
        SandboxOp::Zombies(_) => {}
        SandboxOp::Streak(tag) => {
            use gamemode_iw4::killstreaks::Killstreak;
            let offered = Killstreak::offered(crate::streak_set());
            if let Some(streak) = Killstreak::from_wire_tag(tag).filter(|s| offered.contains(s)) {
                world.client_meta_mut(id).owned_streaks.insert(0, streak);
                world.push_hud_splash(id, streak.pickup_splash(), 0, 0);
                crate::killstreaks::sync_inventory(world, id);
            }
        }
        SandboxOp::CarePackage => {
            let Some(aim) = aim(world, id) else {
                return;
            };
            world.sandbox_next_crate_id = world.sandbox_next_crate_id.wrapping_add(1) & 0x00ff_ffff;
            let crate_id = 0x0800_0000 | world.sandbox_next_crate_id;
            crate::killstreaks::marker_impact(world, tick, id, crate_id, aim.point);
        }
        SandboxOp::Undo => {
            let Some(index) = world.sandbox_props.iter().rposition(|p| p.owner == id) else {
                return;
            };
            let prop = world.sandbox_props.remove(index);
            remove_mover(world, prop.id);
        }
        SandboxOp::Unarm | SandboxOp::Physgun => {
            world.sandbox_grabs.retain(|grab| grab.client != id);
            if let Some(ps) = world.player_mut(id) {
                ps.weapons = [0; 15];
                ps.weapon = 0;
            }
            world.client_meta_mut(id).clear_ammo_inventory();
            world.sandbox_physgun.retain(|holder| *holder != id);
            if op == SandboxOp::Physgun {
                world.sandbox_physgun.push(id);
            }
        }
        // Handled in `step` with the request id, as `give` is.
        SandboxOp::Give { .. } => {}
        SandboxOp::EndMatch => crate::score::end_match_now(world, tick),
        SandboxOp::Skin(skin) => {
            world.sandbox_skins.retain(|(holder, _)| *holder != id);
            if skin.body != 0 {
                world.sandbox_skins.push((id, skin));
            }
        }
        SandboxOp::Npc(op) => {
            let Some(ps) = world.player(id) else {
                return;
            };
            let yaw = ps.viewangles[1];
            let (sin, cos) = yaw.to_radians().sin_cos();
            let at = [
                ps.origin[0] + cos * 96.0,
                ps.origin[1] + sin * 96.0,
                ps.origin[2],
            ];
            world.sandbox_npc_seq = world.sandbox_npc_seq.wrapping_add(1);
            let seq = world.sandbox_npc_seq;
            world.sandbox_npc_requests.push(SandboxNpcRequest {
                seq,
                client: id,
                op,
                at,
                yaw: yaw + 180.0,
            });
            if world.sandbox_npc_requests.len() > NPC_LOG {
                world.sandbox_npc_requests.remove(0);
            }
        }
        SandboxOp::Carry(steps) => {
            // Finer close in, quicker far out, as Gmod's.
            for grab in world.sandbox_grabs.iter_mut().filter(|g| g.client == id) {
                let step = (grab.distance * 0.08).clamp(CARRY_STEP * 0.5, CARRY_STEP * 3.0);
                grab.distance = (grab.distance + f32::from(steps) * step).clamp(CARRY_MIN, REACH);
            }
        }
        SandboxOp::Rotate { yaw, pitch, snap } => {
            let Some(ps) = world.player(id) else {
                return;
            };
            let view_yaw = ps.viewangles[1].to_radians();
            let right = glam::Vec3::new(view_yaw.sin(), -view_yaw.cos(), 0.0);
            let turn = glam::Quat::from_rotation_z(f32::from(yaw).to_radians() * 0.1)
                * glam::Quat::from_axis_angle(right, f32::from(pitch).to_radians() * 0.1);
            // The carried prop; with nothing carried, the one aimed at.
            let built = match world.sandbox_grabs.iter_mut().find(|g| g.client == id) {
                Some(grab) => {
                    let built = (turn * glam::Quat::from_array(grab.turn)).normalize();
                    grab.turn = built.to_array();
                    Some((grab.prop, built))
                }
                None => tool_target(world, id).and_then(|prop_id| {
                    let p = world.sandbox_props.iter().find(|p| p.id == prop_id)?;
                    Some((prop_id, (turn * prop_rotation(p)).normalize()))
                }),
            };
            let Some((prop_id, built)) = built else {
                return;
            };
            let angles = if snap { snapped(built) } else { quat_angles(built) };
            if let Some(index) = world.sandbox_props.iter().position(|p| p.id == prop_id) {
                let p = &mut world.sandbox_props[index];
                [p.pitch, p.yaw, p.roll] = angles;
                let origin = p.origin;
                move_prop(world, index, origin);
            }
        }
        SandboxOp::Resize(steps) => {
            let mut targets: Vec<u32> = world.sandbox_grabs.iter().filter(|g| g.client == id).map(|g| g.prop).collect();
            if targets.is_empty() {
                targets.extend(tool_target(world, id));
            }
            for index in 0..world.sandbox_props.len() {
                if !targets.contains(&world.sandbox_props[index].id) {
                    continue;
                }
                let p = &mut world.sandbox_props[index];
                p.scale = (i16::from(p.scale) + i16::from(steps)).clamp(0, PROP_SCALES.len() as i16 - 1) as u8;
                // A loose prop settles again at its new size.
                p.resting = false;
            }
        }
        SandboxOp::Clear => {
            let (map, spawned): (Vec<_>, Vec<_>) = std::mem::take(&mut world.sandbox_props)
                .into_iter()
                .partition(|prop| prop.owner == MAP_OWNER);
            world.sandbox_props = map;
            for prop in spawned {
                remove_mover(world, prop.id);
            }
        }
    }
}

/// The prop a player aims at that nobody else is carrying: what turning and
/// sizing act on with nothing in hand.
fn tool_target(world: &FrameWorld, id: ClientId) -> Option<u32> {
    let (eye, forward) = view_ray(world, id);
    let (prop, _) = aimed_prop(world, eye, forward)?;
    let free = world.sandbox_grabs.iter().all(|g| g.prop != prop || g.client == id);
    free.then_some(prop)
}

fn remove_mover(world: &mut FrameWorld, id: u32) {
    if let Some(number) = world.gentity_number(model_id(id)) {
        world.remove_script_mover_by_number(number);
    }
}

/// Where a live player is looking, out to [`REACH`].
struct Aim {
    point: [f32; 3],
    forward: [f32; 3],
    blocked: bool,
    yaw: f32,
}

fn aim(world: &FrameWorld, id: ClientId) -> Option<Aim> {
    if world
        .client_meta(id)
        .is_none_or(|meta| meta.lifecycle != ClientLifecycle::Alive)
    {
        return None;
    }
    let ps = world.player(id)?;
    let eye = [
        ps.origin[0],
        ps.origin[1],
        ps.origin[2] + ps.view_height_current,
    ];
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    let forward = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ];
    let reach = [
        eye[0] + forward[0] * REACH,
        eye[1] + forward[1] * REACH,
        eye[2] + forward[2] * REACH,
    ];
    let hit = world.trace_world(eye, reach, [0.0; 3], [0.0; 3], MASK_PLAYER_SOLID);
    let fraction = hit.fraction.clamp(0.0, 1.0);
    Some(Aim {
        point: [
            eye[0] + (reach[0] - eye[0]) * fraction,
            eye[1] + (reach[1] - eye[1]) * fraction,
            eye[2] + (reach[2] - eye[2]) * fraction,
        ],
        forward,
        blocked: fraction < 1.0,
        yaw: ps.viewangles[1],
    })
}

fn spawn_prop(world: &mut FrameWorld, id: ClientId, def_index: u16) {
    let Some(def) = world
        .content()
        .sandbox_prop_defs()
        .get(usize::from(def_index))
        .cloned()
    else {
        diag::info!(Sim, "sandbox: prop #{def_index} is not defined");
        return;
    };
    let Some(Aim {
        point: at,
        forward,
        blocked,
        yaw: player_yaw,
    }) = aim(world, id)
    else {
        diag::info!(Sim, "sandbox: `{}` not spawned: client {} has no aim", def.name, id.0);
        return;
    };
    // Step back from what was hit by the prop's footprint, then settle it on
    // whatever lies below.
    let half_x = (def.maxs[0] - def.mins[0]) * 0.5;
    let half_y = (def.maxs[1] - def.mins[1]) * 0.5;
    let back = if blocked {
        half_x.max(half_y) + 1.0
    } else {
        0.0
    };
    let flat = (forward[0] * forward[0] + forward[1] * forward[1])
        .sqrt()
        .max(1.0e-3);
    let x = at[0] - forward[0] / flat * back;
    let y = at[1] - forward[1] / flat * back;
    let top = at[2] + 8.0;
    let floor = world.trace_world(
        [x, y, top],
        [x, y, top - 4096.0],
        [0.0; 3],
        [0.0; 3],
        MASK_PLAYER_SOLID,
    );
    let ground = top - 4096.0 * floor.fraction.clamp(0.0, 1.0);
    let origin = [x, y, ground - def.mins[2]];
    if let Some(prop_id) = place(world, def_index, origin, player_yaw + 180.0, id) {
        diag::info!(
            Sim,
            "sandbox: client {} spawned `{}` #{prop_id} at {:?}",
            id.0,
            def.name,
            origin
        );
    }
}

fn place(
    world: &mut FrameWorld,
    def: u16,
    origin: [f32; 3],
    yaw: f32,
    owner: ClientId,
) -> Option<u32> {
    if world.sandbox_props.len() >= MAX_PROPS {
        let oldest = world
            .sandbox_props
            .iter()
            .position(|prop| prop.owner != MAP_OWNER)?;
        let oldest = world.sandbox_props.remove(oldest);
        remove_mover(world, oldest.id);
    }
    world.sandbox_next_prop_id = world.sandbox_next_prop_id.wrapping_add(1).max(1);
    let prop_id = world.sandbox_next_prop_id;
    world
        .spawn_script_mover(model_id(prop_id), origin, [0.0, yaw, 0.0])
        .ok()?;
    world.sandbox_props.push(SandboxProp {
        id: prop_id,
        def,
        owner,
        origin,
        yaw,
        pitch: 0.0,
        roll: 0.0,
        scale: PROP_SCALE_ONE,
        // The map's props (structures) stay where the map put them.
        frozen: owner == MAP_OWNER,
        held_by: None,
        velocity: [0.0; 3],
        resting: false,
    });
    Some(prop_id)
}

/// The map editor's process (`jmod-game editor`).
pub(crate) fn editing() -> bool {
    static EDITING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *EDITING.get_or_init(|| std::env::var("JMOD_EDITOR").is_ok_and(|v| v == "1"))
}

/// Stands the map's own props up; called as a Sandbox match starts.
pub(crate) fn spawn_placed(world: &mut FrameWorld) {
    if !world.publishes_snapshot() {
        return;
    }
    let placed = world.content().sandbox_placed().to_vec();
    let mut spawned = 0usize;
    for prop in &placed {
        let Some(id) = place(world, prop.def, prop.origin, prop.yaw, MAP_OWNER) else {
            continue;
        };
        world.sandbox_authored_props.push((prop.source_index, id));
        spawned += 1;
        // Held while the map editor has the match (their spots are what it
        // saves); loose in play.
        if prop.loose
            && prop.mover.is_none()
            && !editing()
            && let Some(p) = world.sandbox_props.iter_mut().find(|p| p.id == id)
        {
            p.frozen = false;
            p.resting = false;
        }
        if let Some(mover) = prop.mover {
            world.sandbox_movers.push(crate::movers::MoverState {
                prop: id,
                group: prop.group,
                home: prop.origin,
                home_yaw: prop.yaw,
                mover,
                t: 0.0,
                dir: 0,
                rest_ms: (mover.wait.max(0.0) * 1000.0) as i32,
            });
        }
        if prop.pitch == 0.0 && prop.roll == 0.0 && prop.scale == PROP_SCALE_ONE {
            continue;
        }
        if let Some(index) = world.sandbox_props.iter().position(|p| p.id == id) {
            let p = &mut world.sandbox_props[index];
            p.pitch = prop.pitch;
            p.roll = prop.roll;
            p.scale = prop.scale.min(PROP_SCALES.len() as u8 - 1);
            move_prop(world, index, prop.origin);
        }
    }
    if !placed.is_empty() {
        diag::info!(
            Sim,
            "sandbox: placed {spawned} of {} map props",
            placed.len()
        );
    }
}

/// A prop the map stands up at the start, by definition index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandboxPlacedProp {
    pub source_index: usize,
    pub def: u16,
    pub origin: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// An index into [`PROP_SCALES`].
    pub scale: u8,
    /// How it moves, when it does.
    pub mover: Option<crate::PropMover>,
    /// Its folder ([`crate::group_hash`]), for triggers.
    pub group: u32,
    /// Starts loose: falls, and is pushed and shot about, like a spawned prop.
    pub loose: bool,
}

/// Handle close-range pickup/drop with Use and the physics gun's controls
/// from each player's buttons this tick:
/// attack grabs the aimed prop and carries it at the distance it was caught,
/// letting go throws it with the speed it was moving; aim while holding
/// freezes it in place, aim otherwise deletes the aimed prop; reload turns a
/// held prop, or unfreezes the aimed one.
pub(crate) fn advance_tools(
    world: &mut FrameWorld,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    msec: i32,
) {
    use playerstate_iw4::buttons::{ADS, ATTACK, RELOAD, USE, USE_RELOAD};
    if world.bootstrap_ref().kind != gamemode_iw4::GameModeKind::Sandbox {
        return;
    }
    let dt = (msec.max(1) as f32) / 1000.0;
    world.sandbox_use_spent.retain_mut(|(_, left)| {
        *left -= msec;
        *left > 0
    });
    for &(id, ref cmd) in cmds {
        let previous = world
            .sandbox_tool_buttons
            .iter()
            .find(|(client, _)| *client == id)
            .map_or(0, |(_, buttons)| *buttons);
        let held = cmd.buttons;
        let pressed = held & !previous;
        match world
            .sandbox_tool_buttons
            .iter_mut()
            .find(|(client, _)| *client == id)
        {
            Some(row) => row.1 = held,
            None => world.sandbox_tool_buttons.push((id, held)),
        }
        let hands_empty = world.player(id).is_some_and(|ps| ps.weapon == 0);
        let alive = world.client_meta(id).is_some_and(|meta| meta.lifecycle == ClientLifecycle::Alive);
        if !hands_empty || !alive {
            // A real weapon, or death, puts the physics gun away for good:
            // it comes back only from the spawn menu.
            world.sandbox_grabs.retain(|grab| grab.client != id);
            world.sandbox_physgun.retain(|holder| *holder != id);
            continue;
        }
        let physgun = world.sandbox_physgun.contains(&id);
        let use_pressed = pressed & (USE | USE_RELOAD) != 0
            && !world.external_motion.contains(&id)
            && !world.sandbox_use_spent.iter().any(|(client, _)| *client == id);
        let (eye, forward) = view_ray(world, id);
        if let Some(index) = world
            .sandbox_grabs
            .iter()
            .position(|grab| grab.client == id)
        {
            let grab = world.sandbox_grabs[index];
            let Some(prop) = world.sandbox_props.iter().position(|p| p.id == grab.prop) else {
                world.sandbox_grabs.remove(index);
                continue;
            };
            if (grab.by_hand && use_pressed) || (!grab.by_hand && held & ATTACK == 0) {
                // The physics gun can throw. A hand-carried prop drops.
                world.sandbox_grabs.remove(index);
                let p = &mut world.sandbox_props[prop];
                p.velocity = if grab.by_hand { [0.0; 3] } else { clamp_speed(grab.velocity) };
                p.resting = false;
                continue;
            }
            if !grab.by_hand && pressed & ADS != 0 {
                // Freeze it where it is, mid-air or not.
                world.sandbox_grabs.remove(index);
                let p = &mut world.sandbox_props[prop];
                p.frozen = true;
                p.velocity = [0.0; 3];
                continue;
            }
            // Held out along the aim, but never through the world: stop just
            // short of the first wall or floor the aim meets.
            let reach = [0, 1, 2].map(|a| eye[a] + forward[a] * grab.distance);
            let hit = world.trace_static_world(eye, reach, [0.0; 3], [0.0; 3], MASK_PLAYER_SOLID);
            let distance =
                (grab.distance * hit.fraction.clamp(0.0, 1.0) - CARRY_CLEARANCE).max(0.0);
            if !grab.by_hand && pressed & RELOAD != 0 {
                // Reload: a quarter-and-a-half turn about the up axis.
                let p = &mut world.sandbox_props[prop];
                p.yaw = (p.yaw + ROTATE_STEP).rem_euclid(360.0);
                world.sandbox_grabs[index].turn = prop_rotation(&world.sandbox_props[prop]).to_array();
            }
            let p = world.sandbox_props[prop];
            let offset = prop_rotation(&p) * (glam::Vec3::from_array(grab.offset) * PROP_SCALES[usize::from(p.scale)]);
            let origin = [0, 1, 2].map(|a| eye[a] + forward[a] * distance + offset[a]);
            let before = p.origin;
            let moved = [0, 1, 2].map(|a| (origin[a] - before[a]) / dt);
            // Smoothed, so a throw follows the swing rather than its last tick.
            world.sandbox_grabs[index].velocity =
                [0, 1, 2].map(|a| grab.velocity[a] * 0.5 + moved[a] * 0.5);
            move_prop(world, prop, origin);
            continue;
        }
        if (physgun && pressed & (ATTACK | ADS | RELOAD) == 0) || (!physgun && !use_pressed) {
            continue;
        }
        let Some((prop_id, distance)) = aimed_prop(world, eye, forward) else {
            continue;
        };
        let Some(prop) = world.sandbox_props.iter().position(|p| p.id == prop_id) else {
            continue;
        };
        if !physgun || pressed & ATTACK != 0 {
            // Leave switches and driven props to their existing interactions.
            if !physgun && (distance > HAND_REACH || world.sandbox_movers.iter().any(|m| m.prop == prop_id)) {
                continue;
            }
            // One holder at a time.
            if world.sandbox_grabs.iter().any(|g| g.prop == prop_id) {
                continue;
            }
            let p = &mut world.sandbox_props[prop];
            p.frozen = false;
            p.resting = false;
            p.velocity = [0.0; 3];
            let caught = [0, 1, 2].map(|a| eye[a] + forward[a] * distance);
            let rotation = prop_rotation(p);
            let world_offset = glam::Vec3::from_array([0, 1, 2].map(|a| p.origin[a] - caught[a]));
            let offset = (rotation.inverse() * world_offset) / PROP_SCALES[usize::from(p.scale)];
            world.sandbox_grabs.push(Grab {
                client: id,
                prop: prop_id,
                by_hand: !physgun,
                distance: if physgun { distance } else { distance.clamp(44.0, 82.0) },
                offset: offset.to_array(),
                turn: rotation.to_array(),
                velocity: [0.0; 3],
            });
        } else if pressed & ADS != 0 {
            let prop = world.sandbox_props.remove(prop);
            world.sandbox_grabs.retain(|grab| grab.prop != prop.id);
            remove_mover(world, prop.id);
        } else {
            // Reload on a frozen prop lets it fall again.
            let p = &mut world.sandbox_props[prop];
            p.frozen = false;
            p.resting = false;
        }
    }
    // Who holds what, for the snapshot (beams) and the physics below.
    let holders: Vec<(u32, ClientId)> = world.sandbox_grabs.iter().map(|g| (g.prop, g.client)).collect();
    for p in &mut world.sandbox_props {
        p.held_by = holders.iter().find(|(prop, _)| *prop == p.id).map(|(_, client)| *client);
    }
}

fn clamp_speed(v: [f32; 3]) -> [f32; 3] {
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if speed > PROP_MAX_SPEED {
        v.map(|c| c * PROP_MAX_SPEED / speed)
    } else {
        v
    }
}

/// The map editor places a map prop at a pose and size: frozen, owned by the
/// map. Its id.
pub(crate) fn editor_place(
    world: &mut FrameWorld,
    def: u16,
    origin: [f32; 3],
    angles: [f32; 3],
    scale: u8,
) -> Option<u32> {
    let id = place(world, def, origin, angles[1], MAP_OWNER)?;
    editor_pose(world, id, origin, angles, scale);
    Some(id)
}

/// The map editor sets a prop's pose and size; it lets go of a held one.
/// Whether the prop exists.
pub(crate) fn editor_pose(
    world: &mut FrameWorld,
    id: u32,
    origin: [f32; 3],
    angles: [f32; 3],
    scale: u8,
) -> bool {
    world.sandbox_grabs.retain(|grab| grab.prop != id);
    let Some(index) = world.sandbox_props.iter().position(|p| p.id == id) else {
        return false;
    };
    let p = &mut world.sandbox_props[index];
    [p.pitch, p.yaw, p.roll] = angles;
    p.scale = scale.min(PROP_SCALES.len() as u8 - 1);
    p.frozen = true;
    p.held_by = None;
    p.velocity = [0.0; 3];
    p.resting = true;
    move_prop(world, index, origin);
    true
}

/// The map editor deletes a prop. Whether it existed.
pub(crate) fn editor_remove(world: &mut FrameWorld, id: u32) -> bool {
    world.sandbox_grabs.retain(|grab| grab.prop != id);
    let Some(index) = world.sandbox_props.iter().position(|p| p.id == id) else {
        return false;
    };
    world.sandbox_props.remove(index);
    remove_mover(world, id);
    true
}

/// Places a prop and its drawn mover at a pose (a driven vehicle), held
/// there frozen. Whether the prop exists.
pub(crate) fn place_prop(world: &mut FrameWorld, prop: u32, origin: [f32; 3], angles: [f32; 3]) -> bool {
    let Some(p) = world.sandbox_props.iter_mut().find(|p| p.id == prop) else {
        return false;
    };
    p.origin = origin;
    [p.pitch, p.yaw, p.roll] = angles;
    p.frozen = true;
    p.held_by = None;
    p.velocity = [0.0; 3];
    p.resting = true;
    if let Some(number) = world.gentity_number(model_id(prop)) {
        world.set_script_mover_pose(number, origin, angles);
    }
    true
}

/// Moves a prop (and its drawn mover and collision) to a spot, as it is turned.
pub(crate) fn move_prop_to(world: &mut FrameWorld, index: usize, origin: [f32; 3]) {
    move_prop(world, index, origin);
}

fn move_prop(world: &mut FrameWorld, index: usize, origin: [f32; 3]) {
    let p = world.sandbox_props[index];
    world.sandbox_props[index].origin = origin;
    if let Some(number) = world.gentity_number(model_id(p.id)) {
        world.set_script_mover_pose(number, origin, [p.pitch, p.yaw, p.roll]);
    }
}

/// A prop's turn as a quaternion: IW4 angles, yaw about z, then pitch about
/// the turned y, then roll about the turned x (Quake's AnglesToAxis).
pub fn prop_rotation(p: &SandboxProp) -> glam::Quat {
    glam::Quat::from_rotation_z(p.yaw.to_radians())
        * glam::Quat::from_rotation_y(p.pitch.to_radians())
        * glam::Quat::from_rotation_x(p.roll.to_radians())
}

/// IW4 angles [pitch, yaw, roll] of a quaternion made as [`prop_rotation`].
fn quat_angles(q: glam::Quat) -> [f32; 3] {
    let (yaw, pitch, roll) = q.to_euler(glam::EulerRot::ZYX);
    [pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()]
}

/// The angles on 45 degree steps.
fn snapped(q: glam::Quat) -> [f32; 3] {
    quat_angles(q).map(|a| (a / ROTATE_STEP).round() * ROTATE_STEP)
}

/// A prop's box turned and sized as it is, as the axis-aligned box around it
/// (relative to its origin).
fn prop_bounds(def: &SandboxPropDef, p: &SandboxProp) -> ([f32; 3], [f32; 3]) {
    let rotation = prop_rotation(p);
    let scale = PROP_SCALES[usize::from(p.scale)];
    let (mut mins, mut maxs) = ([f32::MAX; 3], [f32::MIN; 3]);
    for x in [def.mins[0], def.maxs[0]] {
        for y in [def.mins[1], def.maxs[1]] {
            for z in [def.mins[2], def.maxs[2]] {
                let c = rotation * (glam::Vec3::new(x, y, z) * scale);
                for a in 0..3 {
                    mins[a] = mins[a].min(c[a]);
                    maxs[a] = maxs[a].max(c[a]);
                }
            }
        }
    }
    (mins, maxs)
}

/// The collision box handle for a prop at its size (the clip map holds one
/// per size, in order, from the definition's).
fn prop_cmodel(def: &SandboxPropDef, p: &SandboxProp) -> u32 {
    def.cmodel.saturating_add(u32::from(p.scale))
}

/// Loose props (not frozen, not held) fall, fly when thrown, and come to rest
/// on the world or on top of other props. A resting prop checks now and then
/// that something is still under it.
pub(crate) fn advance_props(world: &mut FrameWorld, msec: i32) {
    // Other modes keep a sandbox map's props, but nothing else spawns any.
    if world.bootstrap_ref().kind != gamemode_iw4::GameModeKind::Sandbox && world.sandbox_props.is_empty() {
        return;
    }
    let dt = (msec.max(1) as f32) / 1000.0;
    let defs = world.content().sandbox_prop_defs().to_vec();
    world.sandbox_rest_round = world.sandbox_rest_round.wrapping_add(1);
    let round = world.sandbox_rest_round;
    let mut fallen = Vec::new();
    for index in 0..world.sandbox_props.len() {
        let p = world.sandbox_props[index];
        if p.frozen || p.held_by.is_some() {
            continue;
        }
        let Some(def) = defs.get(usize::from(p.def)) else {
            continue;
        };
        let (mut mins, mut maxs) = prop_bounds(def, &p);
        // A hair smaller, so a prop sitting flush on the floor is not stuck.
        for a in 0..3 {
            mins[a] += 0.5;
            maxs[a] -= 0.5;
        }
        if p.resting {
            // Every eighth tick (spread over props): still supported?
            if !round.wrapping_add(p.id).is_multiple_of(8) {
                continue;
            }
            let below = [p.origin[0], p.origin[1], p.origin[2] - 2.0];
            let hit = world.trace_static_world(p.origin, below, mins, maxs, MASK_PLAYER_SOLID);
            if hit.fraction < 1.0 || prop_below(world, &defs, index, p.origin, mins, maxs, 2.5).is_some() {
                continue;
            }
            world.sandbox_props[index].resting = false;
        }
        let mut velocity = p.velocity;
        velocity[2] -= PROP_GRAVITY * dt;
        velocity = clamp_speed(velocity);
        let to = [0, 1, 2].map(|a| p.origin[a] + velocity[a] * dt);
        let hit = world.trace_static_world(p.origin, to, mins, maxs, MASK_PLAYER_SOLID);
        if hit.allsolid != 0 {
            // Spawned inside something: leave it be rather than jitter.
            world.sandbox_props[index].velocity = [0.0; 3];
            world.sandbox_props[index].resting = true;
            continue;
        }
        let fraction = hit.fraction.clamp(0.0, 1.0);
        let mut origin = [0, 1, 2].map(|a| p.origin[a] + (to[a] - p.origin[a]) * fraction);
        let mut landed = fraction < 1.0 && hit.normal[2] > 0.7;
        if fraction < 1.0 && !landed {
            // A wall or ceiling: lose the speed into it, keep falling.
            let into = velocity[0] * hit.normal[0] + velocity[1] * hit.normal[1] + velocity[2] * hit.normal[2];
            velocity = [0, 1, 2].map(|a| velocity[a] - hit.normal[a] * into.min(0.0) * 1.2);
            velocity[0] *= 0.6;
            velocity[1] *= 0.6;
        }
        // Falling onto another prop: sit on its top.
        if velocity[2] < 0.0 {
            let drop = p.origin[2] - origin[2] + 0.5;
            if let Some(top) = prop_below(world, &defs, index, p.origin, mins, maxs, drop) {
                origin[2] = top - mins[2] + 0.5;
                landed = true;
            }
        }
        if landed {
            velocity = [0.0; 3];
        }
        {
            let q = &mut world.sandbox_props[index];
            q.velocity = velocity;
            q.resting = landed;
        }
        if origin[2] < PROP_KILL_Z {
            fallen.push(p.id);
            continue;
        }
        move_prop(world, index, origin);
    }
    for id in fallen {
        if let Some(index) = world.sandbox_props.iter().position(|p| p.id == id) {
            world.sandbox_props.remove(index);
            remove_mover(world, id);
        }
    }
}

/// The top of the highest other prop under prop `index` (at `origin` with
/// box `mins`/`maxs`) within `drop` units below its bottom.
fn prop_below(
    world: &FrameWorld,
    defs: &[SandboxPropDef],
    index: usize,
    origin: [f32; 3],
    mins: [f32; 3],
    maxs: [f32; 3],
    drop: f32,
) -> Option<f32> {
    let bottom = origin[2] + mins[2];
    world
        .sandbox_props
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != index)
        .filter_map(|(_, q)| {
            let def = defs.get(usize::from(q.def))?;
            let (qmin, qmax) = prop_bounds(def, q);
            let overlap = (0..2).all(|a| {
                origin[a] + mins[a] < q.origin[a] + qmax[a] && origin[a] + maxs[a] > q.origin[a] + qmin[a]
            });
            let top = q.origin[2] + qmax[2];
            (overlap && top <= bottom + 0.75 && top >= bottom - drop).then_some(top)
        })
        .max_by(f32::total_cmp)
}

fn view_ray(world: &FrameWorld, id: ClientId) -> ([f32; 3], [f32; 3]) {
    let Some(ps) = world.player(id) else {
        return ([0.0; 3], [1.0, 0.0, 0.0]);
    };
    let eye = [
        ps.origin[0],
        ps.origin[1],
        ps.origin[2] + ps.view_height_current,
    ];
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    (
        eye,
        [
            pitch.cos() * yaw.cos(),
            pitch.cos() * yaw.sin(),
            -pitch.sin(),
        ],
    )
}

/// The nearest prop the ray meets before the world blocks it, and how far
/// along the ray it is met.
fn aimed_prop(world: &FrameWorld, eye: [f32; 3], forward: [f32; 3]) -> Option<(u32, f32)> {
    let end = [0, 1, 2].map(|a| eye[a] + forward[a] * REACH);
    let wall = world.trace_static_world(eye, end, [0.0; 3], [0.0; 3], MASK_PLAYER_SOLID);
    let limit = REACH * wall.fraction.clamp(0.0, 1.0);
    let defs = world.content().sandbox_prop_defs().to_vec();
    world
        .sandbox_props
        .iter()
        .filter_map(|prop| {
            let def = defs.get(usize::from(prop.def))?;
            let t = ray_box_in_prop(prop, def, eye, forward)?;
            (t <= limit).then_some((prop.id, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where a ray enters a prop's box, in the prop's own (turned, sized) space.
fn ray_box_in_prop(
    prop: &SandboxProp,
    def: &SandboxPropDef,
    eye: [f32; 3],
    forward: [f32; 3],
) -> Option<f32> {
    let into = prop_rotation(prop).inverse();
    let scale = PROP_SCALES[usize::from(prop.scale)];
    let start = (into * (glam::Vec3::from_array(eye) - glam::Vec3::from_array(prop.origin)) / scale).to_array();
    // Scaled down with the box, so `t` stays in world units.
    let dir = (into * glam::Vec3::from_array(forward) / scale).to_array();
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        if dir[axis].abs() < 1.0e-6 {
            if start[axis] < def.mins[axis] || start[axis] > def.maxs[axis] {
                return None;
            }
            continue;
        }
        let a = (def.mins[axis] - start[axis]) / dir[axis];
        let b = (def.maxs[axis] - start[axis]) / dir[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}

pub(crate) fn linked_brushes(
    props: &[SandboxProp],
    defs: &[SandboxPropDef],
) -> impl Iterator<Item = LinkedBrushCollisionBrush> {
    props.iter().filter_map(|prop| {
        let def = defs.get(usize::from(prop.def))?;
        Some(LinkedBrushCollisionBrush {
            cmodel_handle: prop_cmodel(def, prop),
            origin: prop.origin,
            angles: [prop.pitch, prop.yaw, prop.roll],
        })
    })
}

pub(crate) fn trace_geoms(
    props: &[SandboxProp],
    defs: &[SandboxPropDef],
    epoch: EntityCollisionEpoch,
) -> Vec<EntityCollisionTraceGeom> {
    props
        .iter()
        .filter_map(|prop| {
            let def = defs.get(usize::from(prop.def))?;
            Some(EntityCollisionTraceGeom {
                owner: AuthorityModelOwner::ScriptModel(model_id(prop.id)),
                epoch,
                collision: None,
                dobj_contents: None,
                model_key: Some(def.name.clone()),
                linked_brushes: vec![LinkedBrushCollisionBrush {
                    cmodel_handle: prop_cmodel(def, prop),
                    origin: prop.origin,
                    angles: [prop.pitch, prop.yaw, prop.roll],
                }],
            })
        })
        .collect()
}
