//! Create a Class during a match: the host's edited classes reach the
//! running sim, and apply at the player's next spawn.

use bevy::prelude::*;
use frame::HostClassLoadouts;
use net::AuthorityWorld;

/// Re-projects the host's classes whenever Create a Class changes them while
/// a match runs, and swaps each changed one into the sim's class table.
fn apply_mid_match_class_edits(
    host: Res<HostClassLoadouts>,
    world: Option<ResMut<AuthorityWorld>>,
    weapons: Option<Res<assets::PreparedWeapons>>,
) {
    if !host.is_changed() {
        return;
    }
    let (Some(mut world), Some(weapons)) = (world, weapons) else {
        return;
    };
    if !world.0.is_running() {
        return;
    }
    let rows = crate::match_apply::bootstrap_class_rows(Some(&host));
    let projected: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            crate::match_apply::project_class(
                index as u32,
                row,
                &weapons.0,
                world.0.weapon_combat_rows(),
                world.0.equipment_runtime_rows(),
            )
        })
        .collect();
    for projection in projected {
        let id = projection.def.id.0;
        match world.0.replace_class(projection.def) {
            Ok(true) => diag::info!(
                Sim,
                "class edit: class {id} updated mid-match{}; applies at the next spawn",
                projection
                    .lock_reason
                    .as_deref()
                    .map(|reason| format!(" (locked: {reason})"))
                    .unwrap_or_default()
            ),
            Ok(false) => {}
            Err(error) => diag::warn!(Sim, "class edit: class {id} not updated — {error}"),
        }
    }
}

pub fn register_class_edit(app: &mut App) {
    app.add_systems(Update, apply_mid_match_class_edits);
}
