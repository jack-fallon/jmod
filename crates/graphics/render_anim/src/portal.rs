//! The portal gun (`portalgun`): a blue and an orange portal on flat walls,
//! floors or ceilings; walk, fall or fly into one and come out of the other
//! with your speed and view turned with you. After Portal64: Still Alive
//! (github.com/mwpenny/portal64-still-alive, MIT): `portal_surface.c` fits a
//! portal's rectangle onto the surface it was shot at, nudging it in from
//! edges and away from the other portal; `portal.c` carries position,
//! velocity and facing through, turned half round the portal's up axis.
//!
//! A first cut: the portals are drawn as rings (the console overlay), not
//! windows onto the other side, and the wall behind a portal stays solid, so
//! touching one while moving into it is what sends you through.

use bevy::prelude::*;
use frame::{AppScreen, FaithMode, PORTAL_HALF_HEIGHT, PORTAL_HALF_WIDTH, PortalMode, PortalPlacement};

pub fn register(app: &mut App) {
    app.init_resource::<PortalMode>().add_systems(
        Update,
        update
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .in_set(frame::ClientSet::Present),
    );
}

const ANGLE2SHORT: f32 = 65536.0 / 360.0;
/// The player's box (standing): half width and height.
const PLAYER_HALF_WIDTH: f32 = 15.0;
const PLAYER_HALF_HEIGHT: f32 = 35.0;
/// How far a shot reaches.
const RANGE: f32 = 8192.0;
/// Nudges tried to fit a portal on its surface (units, along its right and
/// up), nearest first.
const NUDGE_STEP: f32 = 8.0;
const NUDGE_MAX: f32 = 48.0;
/// Least speed out of a portal, so you clear it.
const EXIT_SPEED: f32 = 60.0;

#[derive(Default)]
struct Host {
    /// Seconds before the next trip through (no bouncing straight back).
    cooldown: f32,
    /// The pad's triggers last frame: a pull fires once.
    triggers: [bool; 2],
    /// The player's velocity over the last moments (seconds ago, velocity):
    /// a landing or a wall stops the body a frame before it can be carried
    /// through, and the speed it had is what goes through.
    recent: Vec<(f32, Vec3)>,
}

/// How far past a portal's edge an entry still counts (units), and how far
/// back its velocity is remembered.
const ENTRY_MARGIN: f32 = 12.0;
const VELOCITY_MEMORY: f32 = 0.2;

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    screen: Res<AppScreen>,
    local: Res<net::LocalPresentClient>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    mut look: ResMut<net::LookState>,
    (mouse, pad): (Res<ButtonInput<MouseButton>>, Res<frame::NativeGamepadInput>),
    mut faith: ResMut<FaithMode>,
    mut mode: ResMut<PortalMode>,
    mut torn: MessageReader<frame::MatchTornDown>,
    mut host: Local<Host>,
) {
    if torn.read().count() > 0 {
        *mode = PortalMode::default();
        *host = Host::default();
    }
    let dt = time.delta_secs();
    if std::mem::take(&mut mode.toggle_requested) {
        mode.enabled = !mode.enabled;
        if mode.enabled && faith.enabled {
            // One way of moving at a time: Faith sets the player's place.
            faith.toggle_requested = true;
        }
    } else if mode.enabled && faith.enabled && !faith.toggle_requested {
        mode.enabled = false;
    }
    if std::mem::take(&mut mode.clear_requested) {
        mode.portals = [None, None];
    }
    if let Some((_, age)) = &mut mode.flash {
        *age += dt;
    }
    host.cooldown = (host.cooldown - dt).max(0.0);
    let script = mode.script_fire.take();
    let Some(authority) = authority.as_deref_mut() else {
        mode.active = false;
        return;
    };
    let id = local.0;
    let Some(ps) = authority.0.player(id).copied() else {
        mode.active = false;
        return;
    };
    if !mode.enabled || ps.pm_type != 0 || *screen != AppScreen::InGame {
        mode.active = false;
        return;
    }
    mode.active = true;
    // The gun is the only thing in hand.
    authority.0.holster(id);

    let clip = authority.0.player_clip(id);
    let eye = Vec3::from_array(ps.origin) + Vec3::Z * ps.view_height_current;
    let forward = view_forward(ps.viewangles);
    let free = !faith.input_blocked;
    // Left click / right trigger blue, right click / left trigger orange.
    let triggers = [frame::GAMEPAD_RIGHT_TRIGGER, frame::GAMEPAD_LEFT_TRIGGER].map(|b| free && pad.buttons & b != 0);
    let fire = [MouseButton::Left, MouseButton::Right]
        .map(|button| free && mouse.just_pressed(button));
    for which in 0..2 {
        let pulled = triggers[which] && !host.triggers[which];
        if !(fire[which] || pulled || script == Some(which)) {
            continue;
        }
        let other = mode.portals[1 - which];
        match place(&clip, eye, forward, other) {
            Some(portal) => {
                mode.portals[which] = Some(portal);
                mode.status = format!("{} portal at {:?}", NAMES[which], portal.origin.map(f32::round));
            }
            None => {
                mode.flash = Some(("NO PORTAL SURFACE".to_owned(), 0.0));
                mode.status = format!("{} portal: no surface", NAMES[which]);
            }
        }
        diag::info!(World, "portalgun: {}", mode.status);
    }
    host.triggers = triggers;
    // Which portals the overlay may draw: in front of them, nothing between.
    mode.visible = mode.portals.map(|portal| {
        portal.is_some_and(|p| {
            let at = Vec3::from_array(p.origin) + Vec3::from_array(p.normal) * 2.0;
            (eye - at).dot(Vec3::from_array(p.normal)) > 0.0
                && clip.trace(eye.to_array(), at.to_array(), [0.0; 3], [0.0; 3]).fraction >= 0.999
        })
    });

    // Through: touching a portal while moving into it (or standing on a
    // floor portal) comes out of the other.
    if host.cooldown > 0.0 {
        return;
    }
    let [Some(blue), Some(orange)] = mode.portals else {
        return;
    };
    let velocity = Vec3::from_array(ps.velocity);
    for (age, _) in &mut host.recent {
        *age += dt;
    }
    host.recent.retain(|(age, _)| *age <= VELOCITY_MEMORY);
    host.recent.push((0.0, velocity));
    for (from, to) in [(blue, orange), (orange, blue)] {
        let n = Vec3::from_array(from.normal);
        // The point of the body nearest the portal's surface.
        let reach = PLAYER_HALF_WIDTH * (n.x.abs() + n.y.abs()) + PLAYER_HALF_HEIGHT * n.z.abs();
        let centre = Vec3::from_array(ps.origin) + Vec3::Z * PLAYER_HALF_HEIGHT;
        let rel = centre - Vec3::from_array(from.origin);
        let (up, right) = axes(&from);
        let (along, side, high) = (rel.dot(n), rel.dot(right), rel.dot(up));
        // Generous: clipping an edge still goes through.
        let inside = side.abs() < PORTAL_HALF_WIDTH + ENTRY_MARGIN && high.abs() < PORTAL_HALF_HEIGHT + ENTRY_MARGIN;
        if !inside || along < -8.0 {
            continue;
        }
        // The fastest the body has lately been going into the portal: what
        // the collision may have just taken off it.
        let carried_in = host
            .recent
            .iter()
            .map(|(_, v)| *v)
            .min_by(|a, b| a.dot(n).total_cmp(&b.dot(n)))
            .unwrap_or(velocity);
        let closing = (-velocity.dot(n)).max(0.0);
        let gap = along - reach;
        // Through a frame or two before contact, so the collision never gets
        // to stop the body; or on contact if it was coming in lately; or
        // standing on a floor portal.
        let arriving = closing > 1.0 && gap < 4.0 + closing * dt * 2.5;
        let touching = gap < 6.0;
        let came_in = -carried_in.dot(n) > 40.0;
        let floor = n.z > 0.7;
        if !(arriving || (touching && (came_in || floor))) {
            continue;
        }
        let velocity = if -carried_in.dot(n) > closing { carried_in } else { velocity };
        let carry = |v: Vec3| through(&from, &to, v);
        let to_n = Vec3::from_array(to.normal);
        // Where on the exit you come out: as far across as you went in, but
        // all of you inside its edges (a floor portal's side is a wall's up).
        let (to_up, to_right) = axes(&to);
        let carried = carry(rel - n * along);
        let reach_up = PLAYER_HALF_WIDTH * (1.0 - to_up.z.abs()) + PLAYER_HALF_HEIGHT * to_up.z.abs();
        let lateral = to_right * carried.dot(to_right).clamp(-(PORTAL_HALF_WIDTH - PLAYER_HALF_WIDTH), PORTAL_HALF_WIDTH - PLAYER_HALF_WIDTH)
            + to_up * carried.dot(to_up).clamp(-(PORTAL_HALF_HEIGHT - reach_up).max(0.0), (PORTAL_HALF_HEIGHT - reach_up).max(0.0));
        let clearance = PLAYER_HALF_WIDTH * (to_n.x.abs() + to_n.y.abs()) + PLAYER_HALF_HEIGHT * to_n.z.abs() + 2.0;
        let out_centre = Vec3::from_array(to.origin) + lateral + to_n * clearance;
        let origin = out_centre - Vec3::Z * PLAYER_HALF_HEIGHT;
        let mut out_vel = carry(velocity);
        let away = out_vel.dot(to_n);
        if away < EXIT_SPEED {
            out_vel += to_n * (EXIT_SPEED - away);
        }
        let out_forward = carry(forward);
        let yaw = out_forward.y.atan2(out_forward.x).to_degrees();
        let pitch = -out_forward.z.clamp(-1.0, 1.0).asin().to_degrees();
        authority.0.teleport(id, origin.to_array());
        authority.0.set_velocity(id, out_vel.to_array());
        authority.0.set_viewangles(id, [pitch, yaw, 0.0]);
        look.angles[0] = ((pitch - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
        look.angles[1] = ((yaw - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
        host.cooldown = 0.2;
        host.recent.clear();
        diag::info!(World, "portalgun: through to {:?} at {:.0} u/s", origin.map(f32::round), out_vel.length());
        break;
    }
}

const NAMES: [&str; 2] = ["blue", "orange"];

/// The look direction from IW4 view angles (pitch down-positive).
fn view_forward(angles: [f32; 3]) -> Vec3 {
    let (pitch, yaw) = (angles[0].to_radians(), angles[1].to_radians());
    Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin())
}

/// A portal's up and right (right-handed with its normal).
fn axes(portal: &PortalPlacement) -> (Vec3, Vec3) {
    (portal.up_vec(), portal.right_vec())
}

/// A direction carried from one portal to the other.
fn through(from: &PortalPlacement, to: &PortalPlacement, v: Vec3) -> Vec3 {
    frame::carry_direction(from, to, v)
}

/// Where a shot along `forward` from `eye` opens a portal: on the surface it
/// hits, its rectangle flat on that surface with nothing in front of it,
/// nudged in from edges, and clear of the other portal.
fn place(clip: &sim::PlayerClip, eye: Vec3, forward: Vec3, other: Option<PortalPlacement>) -> Option<PortalPlacement> {
    let zero = [0.0; 3];
    let hit = clip.trace(eye.to_array(), (eye + forward * RANGE).to_array(), zero, zero);
    if hit.fraction >= 1.0 || hit.startsolid != 0 {
        return None;
    }
    let n = Vec3::from_array(hit.normal).normalize_or_zero();
    let at = Vec3::from_array(hit.endpos);
    // Walls stand upright; on a floor or ceiling the portal's up runs the
    // way you were looking.
    let up = if n.z.abs() > 0.7 {
        let flat = Vec3::new(forward.x, forward.y, 0.0).normalize_or(Vec3::X);
        (flat - n * flat.dot(n)).normalize()
    } else {
        (Vec3::Z - n * n.z).normalize()
    };
    let right = up.cross(n);
    let plane = n.dot(at);
    let fits = |centre: Vec3| {
        for a in [-1.0, 0.0, 1.0] {
            for b in [-1.0, 0.0, 1.0] {
                let q = centre + right * (a * PORTAL_HALF_WIDTH) + up * (b * PORTAL_HALF_HEIGHT);
                // On the same flat surface...
                let on = clip.trace((q + n * 4.0).to_array(), (q - n * 4.0).to_array(), zero, zero);
                if on.fraction >= 1.0 || Vec3::from_array(on.normal).dot(n) < 0.99 {
                    return false;
                }
                if (n.dot(Vec3::from_array(on.endpos)) - plane).abs() > 1.0 {
                    return false;
                }
                // ...with nothing standing in front of it.
                let front = clip.trace((q + n * 2.0).to_array(), (q + n * 24.0).to_array(), zero, zero);
                if front.fraction < 1.0 {
                    return false;
                }
            }
        }
        // Not over the other portal.
        other.is_none_or(|o| {
            let d = centre - Vec3::from_array(o.origin);
            Vec3::from_array(o.normal).dot(n) < 0.99
                || d.dot(right).abs() >= PORTAL_HALF_WIDTH * 2.0
                || d.dot(up).abs() >= PORTAL_HALF_HEIGHT * 2.0
                || d.dot(n).abs() > 2.0
        })
    };
    let mut nudges = vec![(0.0, 0.0)];
    let mut r = NUDGE_STEP;
    while r <= NUDGE_MAX {
        for (a, b) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            nudges.push((a * r, b * r));
        }
        r += NUDGE_STEP;
    }
    nudges.into_iter().map(|(a, b)| at + right * a + up * b).find(|&c| fits(c)).map(|centre| PortalPlacement {
        origin: (centre + n * 0.5).to_array(),
        normal: n.to_array(),
        up: up.to_array(),
    })
}
