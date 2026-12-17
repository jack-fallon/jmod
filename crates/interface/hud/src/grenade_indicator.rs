//! MW2's nearby-grenade warning: an icon around the crosshair for every live
//! lethal grenade close by, with an arrow pointing the way to it.
//!
//! Lethal means a thrown grenade meant to kill, whichever game it comes from
//! (frag, semtex, sticky grenades, molotovs), not smoke, flash, stun,
//! throwing knives or placed explosives.

use bevy::prelude::*;
use bevy::ui::{Display, FocusPolicy};
use frame::AppScreen;
use net::{CEntityRuntime, LocalPresentClient, PresentedSnapshot};

use crate::images::{HUD_CHROME_NAMESPACE, HudImages};
use crate::ui_write::adopt_display;

pub(crate) const GRENADE_ICON: &str = "hud_grenadeicon";
pub(crate) const GRENADE_POINTER: &str = "hud_grenadepointer";

/// MW2's `cg_hudGrenadeIconMaxRangeFrag`.
const MAX_RANGE: f32 = 256.0;
/// Sizes and the ring's radius in 640x480 units (`cg_hudGrenadeIcon*`).
const ICON_SIZE: f32 = 25.0;
const POINTER_W: f32 = 25.0;
const POINTER_H: f32 = 12.0;
const ICON_OFFSET: f32 = 50.0;
const POINTER_OFFSET: f32 = 20.0;
/// At most this many grenades are shown, the nearest first.
const SLOTS: usize = 8;

/// IW `weapType` grenade.
const WEAPTYPE_GRENADE: i32 = 1;

#[derive(Component)]
pub(crate) struct GrenadeIcon(usize);

#[derive(Component)]
pub(crate) struct GrenadePointer(usize);

pub(crate) fn spawn_grenade_indicator(root: &mut ChildSpawnerCommands) {
    for slot in 0..SLOTS {
        root.spawn((
            GrenadeIcon(slot),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                ..default()
            },
            ImageNode::default(),
            FocusPolicy::Pass,
        ));
        root.spawn((
            GrenadePointer(slot),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                ..default()
            },
            ImageNode::default(),
            UiTransform::IDENTITY,
            FocusPolicy::Pass,
        ));
    }
}

/// Whether a missile of this weapon gets the warning: thrown grenades meant
/// to kill. `offhandClass` alone will not do: semtex, BO2's sticky grenade
/// and C4 share class 5 ("other"), and class 1 also holds barrels, cars and
/// crossbow bolts.
fn is_lethal_grenade(weapons: &assets::PreparedWeapons, weapon: u32) -> bool {
    weapons.0.facts_of(weapon).is_some_and(|facts| facts.weap_type == WEAPTYPE_GRENADE)
        && LETHAL_GRENADES
            .iter()
            .any(|stem| weapons.0.name_of(weapon).contains(stem))
}

/// Name stems of every game's lethal grenades (`frag_grenade_short_mp`,
/// `t6:sticky_grenade_mp`, WaW's `molotov_mp`, `stielhandgranate_mp`...).
const LETHAL_GRENADES: [&str; 5] = [
    "frag_grenade",
    "semtex",
    "sticky_grenade",
    "molotov",
    "stielhandgranate",
];

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_grenade_indicator(
    screen: Res<AppScreen>,
    surface: Res<crate::surface::Hud2dSurface>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    view: Res<frame::ViewSubject>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    entities: Query<&CEntityRuntime>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Query<(&GrenadeIcon, &mut Node, &mut ImageNode), Without<GrenadePointer>>,
    mut last_count: Local<usize>,
    mut pointers: Query<
        (&GrenadePointer, &mut Node, &mut ImageNode, &mut UiTransform),
        Without<GrenadeIcon>,
    >,
) {
    let mut near: Vec<(f32, f32)> = Vec::new();
    let shown = matches!(*screen, AppScreen::InGame)
        && surface.is_ready()
        && !view.hides_hud()
        && presented.alive_player(local.0).is_some();
    let camera = cameras.iter().find(|(c, _)| c.is_active).map(|(_, t)| t);
    if let (true, Some(weapons), Some(transform)) = (shown, weapons.as_deref(), camera) {
        let eye = transform.translation();
        let forward = transform.forward().truncate().normalize_or_zero();
        for runtime in &entities {
            let state = &runtime.next_state;
            if !runtime.in_next_snap()
                || state.e_type != entity_iw4::ET_MISSILE
                || !is_lethal_grenade(weapons, state.index as u32)
            {
                continue;
            }
            let at = Vec3::from_array(runtime.origin);
            let distance = eye.distance(at);
            if distance > MAX_RANGE {
                continue;
            }
            let to = (at - eye).truncate().normalize_or_zero();
            if to == Vec2::ZERO || forward == Vec2::ZERO {
                continue;
            }
            // Counter-clockwise from straight ahead: positive is to the left.
            let angle = forward.perp_dot(to).atan2(forward.dot(to));
            near.push((distance, angle));
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(SLOTS);
    }

    if near.len() != *last_count {
        *last_count = near.len();
        diag::info!(Ui, "grenade indicator: {} grenade(s) near", near.len());
    }
    let handles = if near.is_empty() {
        None
    } else {
        hud_images
            .get(HUD_CHROME_NAMESPACE, GRENADE_ICON, &mut images)
            .zip(hud_images.get(HUD_CHROME_NAMESPACE, GRENADE_POINTER, &mut images))
    };
    if !near.is_empty() && handles.is_none() {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            diag::warn!(Ui, "grenade indicator: `{GRENADE_ICON}` / `{GRENADE_POINTER}` not found");
        });
    }
    let unit = surface.height() / 480.0;
    let centre = Vec2::new(surface.width(), surface.height()) * 0.5;
    for (GrenadeIcon(slot), mut node, mut image) in &mut icons {
        match (near.get(*slot), &handles) {
            (Some(&(_, angle)), Some((icon, _))) => {
                // Screen y grows downwards; the grenade straight ahead is up.
                let dir = Vec2::new(-angle.sin(), -angle.cos());
                let at = centre + dir * ICON_OFFSET * unit;
                let size = ICON_SIZE * unit;
                adopt_display(&mut node, Display::Flex);
                node.left = Val::Px(at.x - size * 0.5);
                node.top = Val::Px(at.y - size * 0.5);
                node.width = Val::Px(size);
                node.height = Val::Px(size);
                image.image = icon.clone();
            }
            _ => adopt_display(&mut node, Display::None),
        }
    }
    for (GrenadePointer(slot), mut node, mut image, mut transform) in &mut pointers {
        match (near.get(*slot), &handles) {
            (Some(&(_, angle)), Some((_, pointer))) => {
                let dir = Vec2::new(-angle.sin(), -angle.cos());
                let at = centre + dir * (ICON_OFFSET + POINTER_OFFSET) * unit;
                let (w, h) = (POINTER_W * unit, POINTER_H * unit);
                adopt_display(&mut node, Display::Flex);
                node.left = Val::Px(at.x - w * 0.5);
                node.top = Val::Px(at.y - h * 0.5);
                node.width = Val::Px(w);
                node.height = Val::Px(h);
                image.image = pointer.clone();
                // The arrow points up; turn it to point out along `dir`.
                transform.rotation = Rot2::radians(-angle);
            }
            _ => adopt_display(&mut node, Display::None),
        }
    }
}
