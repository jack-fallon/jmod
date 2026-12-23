//! The main menu's SSX: its own course, and MW2's two Spec Ops snowmobile
//! races when the player has them.

use super::*;

pub(super) const SCREEN: &str = "ssx_maps";

const TILE_W: f32 = 180.0;
const PICTURE_H: f32 = 101.0;
const TILE_H: f32 = PICTURE_H + 26.0;
const TILE_STEP_X: f32 = 190.0;
const TILES_X: f32 = 40.0;
const TILES_Y: f32 = 130.0;

/// The races whose zones the player has (looked up once).
pub(super) fn installed_races() -> &'static [&'static frame::SsxRace] {
    static FOUND: std::sync::OnceLock<Vec<&'static frame::SsxRace>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        frame::SSX_RACES
            .iter()
            .filter(|race| assets::snowrace::installed(race.zone))
            .collect()
    })
}

/// What SSX on the main menu does: pick a map, or go straight to the course
/// when it is the only one.
pub(super) fn main_button() -> Vec<ScreenCmd> {
    button_for(installed_races())
}

fn button_for(races: &[&frame::SsxRace]) -> Vec<ScreenCmd> {
    if races.is_empty() {
        vec![ride(frame::SSX_MENU_ZONE)]
    } else {
        vec![ScreenCmd::Open(SCREEN.into())]
    }
}

/// Loads a map with the player on the board (`menu_load`).
fn ride(zone: &str) -> ScreenCmd {
    ScreenCmd::Emit(UiIntent::LoadMap(format!("ssx:{zone}")))
}

pub(super) fn screen(races: &[&frame::SsxRace]) -> Screen {
    let mut widgets = retail_lobby_background(SCREEN);
    widgets.push(retail_title(&format!("{SCREEN}/title"), 40.0, 28.0, 272.0, "SSX"));
    widgets.push(label(
        &format!("{SCREEN}/hint"),
        TILES_X,
        96.0,
        400.0,
        20.0,
        0.3,
        "Choose where to ride",
    ));
    let course = (frame::SSX_MENU_ZONE, "SSX PEAK", frame::SSX_MENU_PICTURE);
    let maps = std::iter::once(course).chain(races.iter().map(|race| (race.zone, race.title, race.picture)));
    for (index, (zone, title, picture)) in maps.enumerate() {
        let id = format!("{SCREEN}/{zone}");
        let x = TILES_X + index as f32 * TILE_STEP_X;
        widgets.push(tinted_panel(
            &format!("{id}/plate"),
            x - 2.0,
            TILES_Y - 2.0,
            TILE_W + 4.0,
            TILE_H + 4.0,
            [0.0, 0.0, 0.0, 0.55],
        ));
        let mut tile = button(
            &id,
            x,
            TILES_Y,
            TILE_W,
            TILE_H,
            "",
            vec![ScreenCmd::PlaySound("mouse_click".into()), ride(zone)],
        );
        tile.style.selection_outline = true;
        widgets.push(tile);
        widgets.push(image(
            &format!("{id}/preview"),
            x + 3.0,
            TILES_Y + 3.0,
            TILE_W - 6.0,
            PICTURE_H - 3.0,
            picture,
        ));
        let mut name = label(
            &format!("{id}/name"),
            x,
            TILES_Y + PICTURE_H + 4.0,
            TILE_W,
            18.0,
            0.27,
            title,
        );
        name.style.text_align_mode = 5;
        widgets.push(name);
    }
    widgets.push(retail_button(
        &format!("{SCREEN}/back"),
        40.0,
        414.0,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    map_picker_screen(SCREEN, widgets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loads(screen: &Screen) -> Vec<String> {
        screen
            .widgets
            .iter()
            .flat_map(|widget| &widget.on_activate)
            .filter_map(|cmd| match cmd {
                ScreenCmd::Emit(UiIntent::LoadMap(zone)) => Some(zone.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn ssx_offers_its_course_and_the_races() {
        let races: Vec<_> = frame::SSX_RACES.iter().collect();
        assert_eq!(
            loads(&screen(&races)),
            [
                "ssx:sandbox_ssx",
                "ssx:iw4:so_snowrace1_cliffhanger",
                "ssx:iw4:so_snowrace2_cliffhanger"
            ]
        );
        assert!(matches!(&button_for(&races)[..], [ScreenCmd::Open(name)] if name == SCREEN));
    }

    #[test]
    fn without_the_races_ssx_is_only_its_course() {
        assert_eq!(loads(&screen(&[])), ["ssx:sandbox_ssx"]);
        assert!(matches!(
            &button_for(&[])[..],
            [ScreenCmd::Emit(UiIntent::LoadMap(zone))] if zone == "ssx:sandbox_ssx"
        ));
        assert_eq!(loads(&screen(&[&frame::SSX_RACES[1]])).len(), 2);
    }
}
