use assets::PreparedWeapons;
use bevy::prelude::*;
use bevy::ui::Display;
use frame::{LifeStarted, ViewSubject};
use hud_iw4::{
    CG_CROSSHAIR_ALPHA_DEFAULT, CG_CROSSHAIR_ALPHA_MIN_DEFAULT, CgHipCrosshairGate,
    SCREEN_BLEND_FLASHED, WeaponAdsCrosshairFacts, WeaponReticleFacts, cg_calc_reticle_alpha,
    cg_calc_reticle_spread, cg_hip_crosshair_trans_scale, cg_hip_crosshair_visible,
    cg_is_flashbanged, cg_reticle_draw_size,
};
use movement_iw4::mantle_is_weapon_inactive;
use net::{
    CgFrameClock, ClientCmdTemplate, LocalPresentClient, PresentedSnapshot,
};
use playerstate_iw4::{
    CgIsThirdPersonViewInputs, KillCamMode, PlayerState, cg_is_third_person_view,
};
use weapon_iw4::{
    AIM_SPREAD_MOVE_SPEED_THRESHOLD_DEFAULT, AimSpreadMotion, AimSpreadState, SHORT2ANGLE,
    SpreadOverrideState, WeaponAimSpreadDecayFacts, WeaponSpreadFacts, bg_get_spread_for_weapon,
    bg_get_viewmodel_weapon_index, bg_should_apply_view_org_bob, perk_weap_spread_multiplier,
    pm_adjust_aim_spread_scale,
};

use crate::gaps::{GapCause, HudGap, HudPresentationGaps, ImageMiss, ReticleSlot};
use crate::images::HudImages;
use crate::presentation_scale::{PresentationScale, ScaleClass};
use crate::ui_write::adopt_display;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReticleQuad {
    Side(u8),

    Center,
}

#[derive(Resource, Default)]
pub(crate) struct ReticleAdsLatch {
    last_frac: f32,
    pub(crate) position_to_ads: bool,
}

#[derive(Resource, Default)]
pub(crate) struct ReticleSpreadLatch {
    aim_spread_scale: f32,
    last_viewangles: [f32; 3],
    have_angles: bool,
}
/// One rectangle of the player's custom crosshair (see `frame::Crosshair`).
#[derive(Component)]
pub(crate) struct CrosshairRect(usize);

const CROSSHAIR_RECTS: usize = 64;

pub(crate) fn spawn_reticle(root: &mut ChildSpawnerCommands) {
    for index in 0..CROSSHAIR_RECTS {
        root.spawn((
            CrosshairRect(index),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::NONE),
            Pickable::IGNORE,
        ));
    }
    for quad in [
        ReticleQuad::Side(0),
        ReticleQuad::Side(1),
        ReticleQuad::Side(2),
        ReticleQuad::Side(3),
        ReticleQuad::Center,
    ] {
        root.spawn((
            quad,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                ..default()
            },
            UiTransform::IDENTITY,
            ImageNode::default(),
        ));
    }
}

fn degrees_to_angle_short(deg: f32) -> i32 {
    (deg / SHORT2ANGLE) as i32
}

fn tick_spread_latch(
    latch: &mut ReticleSpreadLatch,
    ps: &PlayerState,
    decay: &WeaponAimSpreadDecayFacts,
    spread_facts: &WeaponSpreadFacts,
    cmd: Option<&ClientCmdTemplate>,
    dt: f32,
) -> f32 {
    if ps.aim_spread_scale > latch.aim_spread_scale {
        latch.aim_spread_scale = ps.aim_spread_scale;
    }
    let dt = dt.max(1e-4);
    let cmd_angles = [
        degrees_to_angle_short(ps.viewangles[0]),
        degrees_to_angle_short(ps.viewangles[1]),
        degrees_to_angle_short(ps.viewangles[2]),
    ];
    let old_angles = if latch.have_angles {
        [
            degrees_to_angle_short(latch.last_viewangles[0]),
            degrees_to_angle_short(latch.last_viewangles[1]),
            degrees_to_angle_short(latch.last_viewangles[2]),
        ]
    } else {
        cmd_angles
    };

    let (forwardmove, rightmove) = match cmd.filter(|c| c.ready) {
        Some(cmd) => (cmd.cmd.forwardmove, cmd.cmd.rightmove),
        None => (0, 0),
    };

    let mut state = AimSpreadState {
        aim_spread_scale: latch.aim_spread_scale,
        spread_override: ps.spread_override,
        spread_override_state: ps.spread_override_state,
    };
    let motion = AimSpreadMotion {
        frametime: dt,
        cmd_angles,
        old_angles,
        forwardmove,
        rightmove,
        velocity_xy: [ps.velocity[0], ps.velocity[1]],
        speed: ps.speed,
        move_speed_threshold: AIM_SPREAD_MOVE_SPEED_THRESHOLD_DEFAULT,
    };
    pm_adjust_aim_spread_scale(
        &mut state,
        spread_facts,
        decay,
        ps.ground_entity_num,
        ps.pm_type,
        ps.e_flags,
        ps.f_weapon_pos_frac,
        &motion,
    );
    latch.aim_spread_scale = state.aim_spread_scale;
    latch.last_viewangles = ps.viewangles;
    latch.have_angles = true;
    latch.aim_spread_scale
}

fn hide_all(quads: &mut Query<(&ReticleQuad, &mut Node, &mut ImageNode, &mut UiTransform)>) {
    for (_, mut node, _, _) in quads.iter_mut() {
        adopt_display(&mut node, Display::None);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_reticle(
    time: Res<Time>,
    surface: Res<crate::surface::Hud2dSurface>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    weapons: Option<Res<PreparedWeapons>>,
    cmd: Option<Res<ClientCmdTemplate>>,
    cameras: Query<&Projection, With<Camera3d>>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut gaps: ResMut<HudPresentationGaps>,
    mut ads_latch: ResMut<ReticleAdsLatch>,
    mut spread_latch: ResMut<ReticleSpreadLatch>,
    cg_clock: Res<CgFrameClock>,
    mut quads: Query<(&ReticleQuad, &mut Node, &mut ImageNode, &mut UiTransform)>,
    life: (
        MessageReader<LifeStarted>,
        Res<ViewSubject>,
        Res<frame::GameSettings>,
        Query<(&CrosshairRect, &mut Node, &mut BackgroundColor), Without<ReticleQuad>>,
        Option<Res<frame::SkateMode>>,
        Option<Res<frame::MinecraftUi>>,
        Option<Res<frame::ViewExtras>>,
    ),
) {
    let (mut started, view, settings, mut custom_rects, skate, minecraft, extras) = life;
    // Shown again at the end if this frame draws a custom crosshair.
    for (_, mut node, _) in custom_rects.iter_mut() {
        adopt_display(&mut node, Display::None);
    }
    for ev in started.read() {
        if ev.client == local.0.0 {
            *spread_latch = ReticleSpreadLatch::default();
            *ads_latch = ReticleAdsLatch::default();
        }
    }
    // A killstreak camera draws its own overlay (`ride_overlay`).
    if skate.is_some_and(|mode| mode.active)
        || minecraft.is_some_and(|ui| ui.active && ui.inventory_open)
        || crate::ride_overlay::local_ride_view(&presented, &local).is_some()
    {
        hide_all(&mut quads);
        return;
    }
    if !surface.is_ready() {
        return;
    }
    let Some(ps) = presented.player(local.0) else {
        hide_all(&mut quads);
        return;
    };
    if ps.pm_type >= playerstate_iw4::PM_TYPE_DEAD {
        hide_all(&mut quads);
        return;
    }

    if ps.f_weapon_pos_frac > ads_latch.last_frac + 1e-4 {
        ads_latch.position_to_ads = true;
    } else if ps.f_weapon_pos_frac + 1e-4 < ads_latch.last_frac {
        ads_latch.position_to_ads = false;
    }
    ads_latch.last_frac = ps.f_weapon_pos_frac;

    let viewmodel_index = bg_get_viewmodel_weapon_index(ps);
    let Some(weapons) = weapons.as_ref() else {
        gaps.raise(GapCause::ReticleNoWeaponCatalog);
        hide_all(&mut quads);
        return;
    };
    let Some(facts) = weapons.0.facts_of(viewmodel_index) else {
        gaps.raise(GapCause::ReticleWeaponNotInCatalog { viewmodel_index });
        hide_all(&mut quads);
        return;
    };
    gaps.clear(HudGap::ReticleWeaponDef);

    let reticle_facts = WeaponReticleFacts {
        i_reticle_min_ofs: facts.i_reticle_min_ofs,
        hip_reticle_side_pos: facts.hip_reticle_side_pos,
        i_reticle_side_size: facts.i_reticle_side_size,
    };
    let ads_xf = WeaponAdsCrosshairFacts {
        ads_aim_pitch: facts.ads_aim_pitch,
        ads_crosshair_in_frac: facts.ads_crosshair_in_frac,
        ads_crosshair_out_frac: facts.ads_crosshair_out_frac,
    };
    let spread_facts = WeaponSpreadFacts {
        stand_min: facts.hip_spread_stand_min,
        ducked_min: facts.hip_spread_ducked_min,
        prone_min: facts.hip_spread_prone_min,
        stand_max: facts.hip_spread_stand_max,
        ducked_max: facts.hip_spread_ducked_max,
        prone_max: facts.hip_spread_prone_max,
    };
    let decay = WeaponAimSpreadDecayFacts {
        decay_rate: facts.hip_spread_decay_rate,
        fire_add: facts.hip_spread_fire_add,
        turn_add: facts.hip_spread_turn_add,
        move_add: facts.hip_spread_move_add,
        ducked_decay: facts.hip_spread_ducked_decay,
        prone_decay: facts.hip_spread_prone_decay,
    };

    let aim_spread = tick_spread_latch(
        &mut spread_latch,
        ps,
        &decay,
        &spread_facts,
        cmd.as_deref(),
        time.delta_secs(),
    );

    let mantle_inactive = mantle_is_weapon_inactive(ps, true);
    let rendering_third_person = (view.hides_hud()
        && ps.kill_cam_entity != playerstate_iw4::ENTITYNUM_NONE)
        || cg_is_third_person_view(CgIsThirdPersonViewInputs {
            pm_type: ps.pm_type,
            other_flags: ps.other_flags,
            link_flags: ps.link_flags,
            cg_third_person: false,
            in_killcam: view.hides_hud(),
            killcam_mode: KillCamMode::Mode0,
        });
    let gate = CgHipCrosshairGate {
        rendering_third_person,
        e_flags: ps.e_flags,
        other_flags: ps.other_flags,
        viewmodel_weapon_index: viewmodel_index as i32,
        flashbanged: cg_is_flashbanged(
            cg_clock.time(),
            ps.shellshock_time,
            ps.shellshock_duration,
            SCREEN_BLEND_FLASHED,
        ) != 0,
        draw_hud: true,
        dvars_allow: true,
        f_weapon_pos_frac: ps.f_weapon_pos_frac,
        cg_draw_gun: true,

        bob_gate: bg_should_apply_view_org_bob(
            false,
            ps.pm_type,
            ps.other_flags,
            ps.link_flags,
            ps.e_flags,
            ps.f_weapon_pos_frac,
            facts.overlay_reticle,
        ),
        weaponstate_primary: ps.weaponstate_primary,
        weaponstate_secondary: ps.weaponstate_secondary,
        last_weapon_hand: ps.last_weapon_hand,
        mantle_weapon_inactive: mantle_inactive,
    };
    if !cg_hip_crosshair_visible(&gate) {
        hide_all(&mut quads);
        return;
    }

    let Some(assets) = weapons.0.reticle_of(viewmodel_index) else {
        gaps.raise(GapCause::ReticleNoAuthoredMaterials { viewmodel_index });
        hide_all(&mut quads);
        return;
    };

    let Some(tan_half) = cameras.iter().find_map(|p| match p {
        Projection::Perspective(persp) => Some((persp.fov * 0.5).tan()),
        _ => None,
    }) else {
        hide_all(&mut quads);
        return;
    };
    let trans_scale = cg_hip_crosshair_trans_scale(
        ps.f_weapon_pos_frac,
        ads_latch.position_to_ads,
        &ads_xf,
        tan_half,
    );
    let side_size_v = cg_reticle_draw_size(&reticle_facts, trans_scale);
    let cone = bg_get_spread_for_weapon(
        ps.view_height_current,
        ps.spread_override,
        SpreadOverrideState::from_i32(ps.spread_override_state),
        &spread_facts,
        perk_weap_spread_multiplier(ps.perks[0]),
    );
    let cs = if extras.as_ref().is_some_and(|e| e.cs_view) {
        weapon_iw4::counter_strike_spread_factor(ps.velocity, ps.ground_entity_num, ps.e_flags, facts.overlay_reticle != 0)
    } else {
        1.0
    };
    let gap_v = cg_calc_reticle_spread(
        cone.min * cs,
        cone.max * cs,
        aim_spread,
        trans_scale,
        tan_half,
        &reticle_facts,
        side_size_v,
    );

    let center_size_v = assets.center_size as f32 * trans_scale;
    let alpha = cg_calc_reticle_alpha(
        1.0,
        CG_CROSSHAIR_ALPHA_DEFAULT,
        CG_CROSSHAIR_ALPHA_MIN_DEFAULT,
        aim_spread,
    );

    let scale = PresentationScale::from_window(surface.width(), surface.height());
    let factor = scale.factor(ScaleClass::ProjectionBound);
    // The crosshair stays at the centre of the view, where shots go. It does
    // not follow `CgViewweaponAim`: that is the gun's own direction while
    // aiming down sights, so the crosshair jumped off centre with the gun's
    // sway as each aim began and ended. Only scope overlays (`iris`) use it.
    let cx = scale.width() * 0.5;
    let cy = scale.height() * 0.5;

    // A T6 weapon's own crosshair is a BO2 UI image; the rest, and a T6
    // one BO2 has no picture for, read the content namespace's.
    let content_ns = weapons
        .0
        .namespace_of(viewmodel_index)
        .unwrap_or(crate::images::HUD_CHROME_NAMESPACE);
    let weapon_ns = weapons
        .0
        .reticle_namespace_of(viewmodel_index)
        .unwrap_or(content_ns);
    let center = resolve_slot(
        ReticleSlot::Center,
        assets.center_authored,
        &assets.center_image,
        [weapon_ns, content_ns],
        &mut hud_images,
        &mut images,
    );
    let side = resolve_slot(
        ReticleSlot::Side,
        assets.side_authored,
        &assets.side_image,
        [weapon_ns, content_ns],
        &mut hud_images,
        &mut images,
    );
    let center_handle = center.handle();
    let side_handle = side.handle();
    match material_gap_cause(&center, &side) {
        Some(cause) => gaps.raise(cause),
        None => gaps.clear(HudGap::ReticleMaterial),
    }

    // Counter-Strike mode draws Counter-Strike's crosshair: a green cross
    // that opens up as you move and jump.
    let crosshair = if extras.as_ref().is_some_and(|e| e.cs_view) {
        frame::Crosshair::COUNTER_STRIKE
    } else {
        settings.crosshair
    };
    if !crosshair.is_retail() {
        hide_all(&mut quads);
        let [r, g, b] = crosshair.rgb();
        let (ox, oy) = (cx, cy);
        let spread = (gap_v[0] * 0.5).max(0.0);
        let rects = crosshair.rects(spread);
        for (rect, mut node, mut color) in custom_rects.iter_mut() {
            let Some(&([x, y, w, h], outline)) = rects.get(rect.0) else {
                continue;
            };
            adopt_display(&mut node, Display::Flex);
            node.left = Val::Px(ox + x * factor);
            node.top = Val::Px(oy + y * factor);
            node.width = Val::Px((w * factor).max(1.0));
            node.height = Val::Px((h * factor).max(1.0));
            color.0 = if outline {
                Color::srgba(0.0, 0.0, 0.0, alpha * 0.9)
            } else {
                Color::srgba(r, g, b, alpha)
            };
        }
        return;
    }

    // A tight gun under a wide view and Steady Aim closed the lines up to a
    // dot no game shows: never nearer than MW2's rifles come.
    let nearest = if cone.min > 0.0 { NEAREST_LINES * trans_scale } else { 0.0 };
    let gap = gap_v[0].max(nearest) * factor;
    let density = surface.density();
    let lines = side_handle
        .as_ref()
        .and_then(|handle| images.get(handle))
        .and_then(line_of)
        .map(|line| SmallLines::new(line, [cx, cy], side_size_v[0] * factor, gap, density));
    for (quad, mut node, mut image_node, mut xform) in quads.iter_mut() {
        let (handle, size_v, offset) = match *quad {
            ReticleQuad::Center => (center_handle.clone(), center_size_v, None),
            ReticleQuad::Side(i) => (side_handle.clone(), side_size_v[0], Some(i)),
        };
        let Some(handle) = handle else {
            adopt_display(&mut node, Display::None);
            continue;
        };
        if size_v <= 0.0 {
            adopt_display(&mut node, Display::None);
            continue;
        }
        let size = size_v * factor;

        let (dx, dy, turns) = match offset {
            None => (0.0, 0.0, 0u8),
            Some(0) => (0.0, -(gap_v[1] * factor), 0),
            Some(1) => (gap_v[0] * factor, 0.0, 1),
            Some(2) => (0.0, gap_v[1] * factor, 2),
            Some(_) => (-(gap_v[0] * factor), 0.0, 3),
        };
        let ([left, top], size) = match (offset, &lines) {
            (Some(_), Some(lines)) => (lines.corner(turns), lines.size),
            _ => ([cx + dx - size * 0.5, cy + dy - size * 0.5], size),
        };
        adopt_display(&mut node, Display::Flex);
        node.left = Val::Px(left);
        node.top = Val::Px(top);
        node.width = Val::Px(size);
        node.height = Val::Px(size);
        xform.rotation = Rot2::degrees(f32::from(turns) * 90.0);
        image_node.image = handle;
        image_node.color = Color::srgba(1.0, 1.0, 1.0, alpha);
    }
}

/// The least distance of the crosshair's lines from its centre, in 480ths of
/// the screen's height.
const NEAREST_LINES: f32 = 10.9;

/// A small line picture's width in texels, and how far its line stands right
/// of the middle.
fn line_of(image: &Image) -> Option<(f32, f32)> {
    use bevy::render::render_resource::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width != height
        || !(4..=16).contains(&width)
        || !matches!(image.texture_descriptor.format, Rgba8Unorm | Rgba8UnormSrgb)
    {
        return None;
    }
    let data = image.data.as_ref()?.get(..width * height * 4)?;
    let (mut sum, mut at) = (0.0, 0.0);
    for (i, texel) in data.chunks_exact(4).enumerate() {
        let alpha = f32::from(texel[3]);
        sum += alpha;
        at += alpha * ((i % width) as f32 + 0.5);
    }
    if sum <= 0.0 {
        return None;
    }
    // Shading moves the mean a little; lines stand on half texels.
    let off = ((at / sum - width as f32 * 0.5) * 2.0).round() * 0.5;
    (off.abs() <= 1.0).then_some((width as f32, off))
}

/// The four lines of a small crosshair on whole screen pixels, the same on
/// every side. Every game's picture has its line half a texel off the middle,
/// so turned to the four sides the lines missed each other like a pinwheel.
struct SmallLines {
    centre: [f32; 2],
    size: f32,
    gap: f32,
    /// How far the picture moves to put its line on the middle.
    shift: f32,
}

impl SmallLines {
    fn new((width, off): (f32, f32), centre: [f32; 2], size: f32, gap: f32, density: f32) -> Self {
        // In screen pixels, a whole number to a texel.
        let texel = (size * density / width).round().max(1.0);
        let size = texel * width;
        let shift = -off * texel;
        // What puts every corner on a pixel: the centre takes the half the
        // shift has, and the distance the same.
        let half = (size * 0.5 + shift).rem_euclid(1.0);
        let centre = centre.map(|at| (at * density).floor() + half);
        let along = (size * 0.5 + half).rem_euclid(1.0);
        let gap = (gap * density - along).round() + along;
        Self {
            centre: centre.map(|at| at / density),
            size: size / density,
            gap: gap / density,
            shift: shift / density,
        }
    }

    /// The top left corner of the picture turned `turns` quarters from the top.
    fn corner(&self, turns: u8) -> [f32; 2] {
        let (x, y) = match turns {
            0 => (self.shift, -self.gap),
            1 => (self.gap, self.shift),
            2 => (-self.shift, self.gap),
            _ => (-self.gap, -self.shift),
        };
        [self.centre[0] + x - self.size * 0.5, self.centre[1] + y - self.size * 0.5]
    }
}

#[cfg(test)]
mod tests {
    use super::SmallLines;

    /// Whatever the window, each corner is on a pixel and opposite lines face
    /// each other at the same distance.
    #[test]
    fn small_crosshairs_are_even() {
        for (height, density) in [(480.0, 1.0), (720.0, 1.0), (1080.0, 1.0), (1085.0, 2.0), (900.0, 2.0), (1440.0, 1.0)] {
            for gap in [3.3, 7.26, 10.9, 17.5] {
                let f = height / 480.0;
                let lines = SmallLines::new((8.0, -0.5), [height, height * 0.5], 8.0 * f, gap * f, density);
                let corners = [0, 1, 2, 3].map(|turn| lines.corner(turn).map(|at| at * density));
                for at in corners.iter().flatten() {
                    assert!((at - at.round()).abs() < 1e-2, "{height} {density} {gap}: {at}");
                }
                let middle = |turn: usize| corners[turn].map(|at| at + lines.size * density * 0.5);
                let (top, right, bottom, left) = (middle(0), middle(1), middle(2), middle(3));
                let shift = lines.shift * density;
                assert!((top[0] - shift - (bottom[0] + shift)).abs() < 1e-2);
                assert!((right[1] - shift - (left[1] + shift)).abs() < 1e-2);
                let c = lines.centre.map(|at| at * density);
                let reach = [c[1] - top[1], right[0] - c[0], bottom[1] - c[1], c[0] - left[0]];
                assert!(reach.iter().all(|r| (r - reach[0]).abs() < 1e-2), "{reach:?}");
            }
        }
    }
}

struct SlotResolution {
    slot: ReticleSlot,

    authored: bool,
    image: SlotImage,
}

enum SlotImage {
    Unnamed,

    Drawn(Handle<Image>),

    Missing { name: String, miss: ImageMiss },
}

impl SlotResolution {
    fn handle(&self) -> Option<Handle<Image>> {
        match &self.image {
            SlotImage::Drawn(handle) => Some(handle.clone()),
            SlotImage::Unnamed | SlotImage::Missing { .. } => None,
        }
    }
}

fn resolve_slot(
    slot: ReticleSlot,
    authored: bool,
    name: &Option<String>,
    namespaces: [assets::AssetNamespace; 2],
    hud_images: &mut HudImages,
    images: &mut Assets<Image>,
) -> SlotResolution {
    let image = match name.as_deref() {
        None => SlotImage::Unnamed,
        Some(name) => match hud_images.get(namespaces[0], name, images).or_else(|| {
            (namespaces[1] != namespaces[0])
                .then(|| hud_images.get(namespaces[1], name, images))
                .flatten()
        }) {
            Some(handle) => SlotImage::Drawn(handle),
            None => SlotImage::Missing {
                name: name.to_owned(),
                miss: hud_images.miss_reason(),
            },
        },
    };
    SlotResolution {
        slot,
        authored,
        image,
    }
}

fn material_gap_cause(center: &SlotResolution, side: &SlotResolution) -> Option<GapCause> {
    slot_gap_cause(center).or_else(|| slot_gap_cause(side))
}

fn slot_gap_cause(resolution: &SlotResolution) -> Option<GapCause> {
    if !resolution.authored {
        return None;
    }
    match &resolution.image {
        SlotImage::Drawn(_) => None,
        SlotImage::Unnamed => Some(GapCause::ReticleSlotNamesNoImage {
            slot: resolution.slot,
        }),
        SlotImage::Missing { name, miss } => Some(GapCause::ReticleImageMissing {
            slot: resolution.slot,
            name: name.clone(),
            miss: *miss,
        }),
    }
}
