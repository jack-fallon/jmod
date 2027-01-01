//! The pictures of Black Ops 2's Zombies HUDs, for a match on any map: the
//! blood its first maps share, and the dials of Mob of the Dead, Buried and
//! Origins.

use std::collections::BTreeSet;
use std::sync::Mutex;

use asset_material::ZoneUiRgba;

/// The zone the pictures of a set are in: a dial's own map.
fn zone_of(set: &str) -> &'static str {
    match set {
        "hell" => "t6:zm_prison",
        "buried" => "t6:zm_buried",
        "tomb" => "t6:zm_tomb",
        "highrise" => "t6:zm_highrise",
        "transit" => "t6:zm_transit",
        // Any map: the pictures are in the zone beside it.
        _ => "t6:zm_transit",
    }
}

/// Whether the HUD draws `name`.
pub(super) fn wanted(name: &str) -> bool {
    name.starts_with("specialty_") && name.ends_with("_zombies")
        || name.ends_with("_zm_icon")
        || [
            "specialty_electric_cherry_zombie",
            "hud_zombie_afterlife_meter",
            "hud_chalk_",
            "chalkmarks_hellcatraz_",
            "hud_dpad_blood",
            "scorebar_zom_",
            "zm_hud_icon_",
            "waypoint_revive_zm",
            "zom_hud_",
            "hud_zm_hell_dpad",
            "hud_zm_buried_dpad",
            "hud_zm_tomb_dpad",
            "hud_zm_num_",
        ]
        .iter()
        .any(|start| name.starts_with(start))
}

fn load(set: &str) -> Result<Vec<(String, ZoneUiRgba)>, String> {
    let root = crate::games_root_from_env()?;
    let path = crate::find_zone_file(&root, zone_of(set))?.path;
    let mut report = Vec::new();
    let mut zones = Vec::new();
    let common = path.with_file_name("common_zm.ff");
    let own = (set != "shared").then(|| path.clone());
    let beside = (set == "transit").then(|| path.with_file_name("so_zclassic_zm_transit.ff"));
    // Die Rise's and Buried's navigation cards are in here.
    let patch = path.with_file_name("patch_zm.ff");
    let patch = Some(patch).filter(|path| path.is_file());
    for path in own.into_iter().chain(beside).chain([common]).chain(patch) {
        let image = asset_transport::open_t6_zone(&path).map_err(|error| format!("{error:?}"))?;
        zones.push(fastfile_t6::load_zone(super::schema()?, &image.bytes, |_, _| true).0);
    }
    let ipaks = super::open_ipaks(&path, &mut report);
    let zones: Vec<_> = zones.iter().collect();
    Ok(super::zombies_hud_pictures(&zones, &ipaks, &mut report))
}

/// Brings in the pictures of `set` (`hell`, `buried`, `tomb`, or the ones all
/// maps share) unless they were asked for before; they appear when read.
pub fn want_bo2_zombies_hud(set: &'static str) {
    static ASKED: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    if !ASKED
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(set)
    {
        return;
    }
    let started = std::thread::Builder::new()
        .name("bo2 zombies hud".into())
        .spawn(move || {
            let began = std::time::Instant::now();
            match load(set) {
                Ok(pictures) => {
                    diag::info!(
                        Ui,
                        "BO2 zombies HUD: {} pictures of `{set}` in {} ms",
                        pictures.len(),
                        began.elapsed().as_millis()
                    );
                    asset_material::store_zone_ui_images(asset_core::AssetNamespace::T6, pictures);
                }
                Err(error) => diag::info!(Ui, "BO2 zombies HUD: `{set}`: {error}"),
            }
        });
    if let Err(error) = started {
        diag::warn!(Ui, "BO2 zombies HUD: no thread: {error}");
    }
}
