//! One physical solve for the board, skater and original animation targets.
//! The caller publishes forces and drive targets before entering this phase.
mod assembly_contacts;
mod diagnostics;
use super::{GamePhysics, SkaterRuntime, colliders, skeleton_colliders};
use skate_core::physics::{
    board::BodyId,
    board_step::{ATTACHED_REACTION_BASE, AttachedStep},
    skeleton_animation_record::{AnimationPartTransform, IDENTITY},
    skeleton_body::PART_COUNT,
};

pub(super) fn advance(
    physics: &mut GamePhysics,
    skater: &mut SkaterRuntime,
    truck_targets: [f32; 2],
) -> Result<(), String> {
    repair_non_finite(physics, skater);
    let before = diagnostics::snapshot(physics, skater);
    diagnostics::validate(&before, "before shared solve").map_err(|error| format!(
        "{error}; com_frame={:?}; lifted_com_frame={:?}; animation_root={:?}; biped_position={:?}; biped_surface={:?}",
        skater.animated_skeleton.board_frames.com_frame,
        skater.animated_skeleton.board_frames.lifted_com_frame,
        skater.animated_skeleton.roots.animation_to_world,
        skater.biped_ground.controller.state.position_368,
        skater.biped_ground.controller.state.surface,
    ))?;
    let mut board_volumes = colliders::world_volumes(&physics.board, &physics.settings);
    board_volumes.retain(|volume| skater.board_possession_live.volume_enabled(volume.body));
    let skeleton_volumes =
        skeleton_colliders::enabled_volumes(&skater.skeleton, &skater.skeleton_collision)?;
    // Each native assembly has its own query record and retention buffer.
    // Skeleton82BE5094 passes false to82768728: its edge threshold is -1,
    // whereas the board requests .999. GroundPipeline supplies the remaining
    // shared values. Do not let the second query overwrite the first's rows.
    let mut contacts = physics
        .world
        .query_primitives(&board_volumes, physics.query, physics.retention)
        .to_vec();
    let mut skeleton_query = physics.query;
    skeleton_query.edge_cos_bend_normal_threshold = -1.0;
    let mut skeleton_world_volumes = skeleton_volumes.clone();
    skeleton_colliders::retain_world_volumes(
        &mut skeleton_world_volumes,
        &skater.skeleton_collision,
    );
    contacts.extend_from_slice(physics.world.query_primitives(
        &skeleton_world_volumes,
        skeleton_query,
        physics.retention,
    ));
    assembly_contacts::append(
        &mut contacts,
        &board_volumes,
        &skeleton_volumes,
        physics.board.collision_group(),
        &skater.skeleton_collision,
    )?;
    // Remote actors use separate reaction indices after skeleton and targets.
    // Never apply the single-skater self-culling bitmap to another player.
    let before_remote = contacts.len();
    for a in board_volumes.iter().chain(&skeleton_volumes) {
        for b in &physics.network_proxies.volumes {
            let (ac, ar) = super::network::bounds(a.primitive);
            let (bc, br) = super::network::bounds(b.primitive);
            if ac.distance_squared(bc) <= (ar + br + 0.05).powi(2) {
                assembly_contacts::append_pair(&mut contacts, a, b);
            }
        }
    }
    physics.network_contacts = contacts.len() - before_remote;
    physics.contact_count = contacts.len();
    let dt = physics.settings.step.simulation.time_step;
    let mut joints =
        skater
            .skeleton_joints
            .build(skater.skeleton.bodies(), ATTACHED_REACTION_BASE, dt);
    let mut drives = skater.skeleton_drives.build(
        skater.skeleton.bodies(),
        ATTACHED_REACTION_BASE,
        ATTACHED_REACTION_BASE + PART_COUNT,
        dt,
    );
    let skeleton_drive_count = drives.rows.len();
    //82D74FD8: persistent hand drives share the deck and skeleton reactions.
    skater.board_possession.append_drives(
        physics.board.bodies()[BodyId::Deck.index()],
        [skater.skeleton.bodies()[3], skater.skeleton.bodies()[7]],
        BodyId::Deck.index(),
        [ATTACHED_REACTION_BASE + 3, ATTACHED_REACTION_BASE + 7],
        dt,
        &mut drives.rows,
    );
    let bodies = skater
        .skeleton
        .bodies_mut()
        .iter_mut()
        .chain(skater.skeleton_drives.targets.bodies.iter_mut())
        .chain(physics.network_proxies.bodies.iter_mut())
        .collect();
    physics.board.advance_attached(
        &contacts,
        truck_targets,
        physics.settings.step,
        AttachedStep {
            bodies,
            contacts: &mut [],
            joints: &mut joints,
            drives: &mut drives.rows,
        },
    );
    if let Err(error) = diagnostics::validate(
        &diagnostics::snapshot(physics, skater),
        "after shared solve",
    ) {
        return Err(format!(
            "{error}; input_bodies={before:?}; contacts={contacts:?}; joints={joints:?}; drives={:?}",
            drives.rows
        ));
    }
    skater
        .skeleton
        .publish_physical_record(deck_frame(&physics.board));
    // These solved rows are consumed by the actual collision/drive feedback
    // phase; keep their identity and impulses after the shared solve.
    // Possession drives have no skeleton spy identity. They participate in the
    // same solve above, but must not enter the skeleton-only feedback batch.
    drives.rows.truncate(skeleton_drive_count);
    skater.solved_drives = Some(drives);
    Ok(())
}

pub(super) fn deck_frame(
    board: &skate_core::physics::board_runtime::BoardRuntime,
) -> AnimationPartTransform {
    let deck = board.part_transforms()[BodyId::Deck.index()];
    let mut frame = IDENTITY;
    for (axis, column) in deck.basis.columns.iter().enumerate() {
        frame[axis][..3].copy_from_slice(column);
    }
    frame[3] = [
        deck.translation.x,
        deck.translation.y,
        deck.translation.z,
        0.0,
    ];
    frame
}

/// A non-finite value from a branch the port does not finish cleanly yet (a
/// degenerate transform off the board, seen while walking with the board in
/// hand) stopped the whole session at the check above. Put the poisoned
/// roots and bodies back in a finite state first: identity turn at the
/// skater's feet, at rest. One frame's hitch instead of a lost session.
fn repair_non_finite(physics: &mut GamePhysics, skater: &mut SkaterRuntime) {
    use skate_core::math::{Basis3, Vector3};
    use skate_core::physics::rigid_body::RetailQuaternion;
    let finite3 = |v: [f32; 3]| v.iter().all(|c| c.is_finite());
    let feet = skater.biped_ground.controller.state.position_368;
    let deck = physics.board.bodies()[BodyId::Deck.index()].rates.position;
    let fallback = if finite3([feet[0], feet[1], feet[2]]) {
        [feet[0], feet[1], feet[2]]
    } else if finite3([deck.x, deck.y, deck.z]) {
        [deck.x, deck.y, deck.z]
    } else {
        [0.0; 3]
    };
    let mut repaired: Vec<&str> = Vec::new();
    // Identity turn, keeping a finite translation (else the feet).
    let fix_transform = |t: &mut [[f32; 4]; 4]| -> bool {
        if t.iter().flatten().all(|v| v.is_finite()) {
            return false;
        }
        let keep = t[3];
        let translation = if finite3([keep[0], keep[1], keep[2]]) { [keep[0], keep[1], keep[2]] } else { fallback };
        *t = IDENTITY;
        t[3] = [translation[0], translation[1], translation[2], 1.0];
        true
    };
    let roots = &mut skater.animated_skeleton.roots;
    let root_fixed = fix_transform(&mut roots.animation_to_world);
    if root_fixed || !roots.world_to_animation.iter().flatten().all(|v| v.is_finite()) {
        let t = roots.animation_to_world[3];
        roots.world_to_animation = IDENTITY;
        roots.world_to_animation[3] = [-t[0], -t[1], -t[2], 1.0];
        repaired.push("animation root");
    }
    let frames = &mut skater.animated_skeleton.board_frames;
    if fix_transform(&mut frames.com_frame) {
        repaired.push("com frame");
    }
    if fix_transform(&mut frames.lifted_com_frame) {
        repaired.push("lifted com frame");
    }
    if fix_transform(&mut skater.skeleton.animation_to_world) {
        repaired.push("skeleton root");
    }
    let mut bodies = 0usize;
    let mut fix_body = |body: &mut skate_core::physics::assembly::BodySnapshot| {
        let r = &mut body.rates;
        let vectors = [r.position, r.linear_velocity, r.angular_velocity, r.force_acceleration, r.torque_acceleration];
        let q = r.orientation;
        let ok = vectors.iter().all(|v| finite3([v.x, v.y, v.z]))
            && [q.x, q.y, q.z, q.w].iter().all(|c| c.is_finite())
            && r.basis.columns.iter().flatten().all(|v| v.is_finite())
            && r.world_inverse_inertia.columns.iter().flatten().all(|v| v.is_finite());
        if ok {
            return;
        }
        if !finite3([r.position.x, r.position.y, r.position.z]) {
            r.position = Vector3::new(fallback[0], fallback[1], fallback[2]);
        }
        r.orientation = RetailQuaternion { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
        r.basis = Basis3 { columns: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        if !r.world_inverse_inertia.columns.iter().flatten().all(|v| v.is_finite()) {
            r.world_inverse_inertia = Basis3 { columns: [[0.0; 3]; 3] };
        }
        let zero = Vector3::new(0.0, 0.0, 0.0);
        (r.linear_velocity, r.angular_velocity, r.force_acceleration, r.torque_acceleration) = (zero, zero, zero, zero);
        r.kinetic_energy = 0.0;
        bodies += 1;
    };
    for body in physics.board.bodies_mut() {
        fix_body(body);
    }
    fix_body(&mut physics.board.hook_mut().body);
    for body in skater.skeleton.bodies_mut() {
        fix_body(body);
    }
    for body in skater.skeleton_drives.targets.bodies.iter_mut() {
        fix_body(body);
    }
    if bodies > 0 || !repaired.is_empty() {
        eprintln!("SKATE_REPAIRED non-finite {repaired:?} and {bodies} bodies at {fallback:?}");
    }
}
