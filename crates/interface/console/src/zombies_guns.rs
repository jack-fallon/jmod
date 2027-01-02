//! The Zombies Guns window: the pistol a match of Zombies starts with and
//! what its mystery box holds, from every installed game; and those picks
//! handed to the match.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use ui::{BoxGuns, PickedGun, ZombiesGunsPage};

use crate::gungame::{Choice, left_out, weapon_choices};
use crate::sandbox_menu::WEAPON_GAMES;

/// What the lists are narrowed to.
#[derive(Default)]
pub(crate) struct Narrowed {
    game: usize,
    search: String,
    kind: usize,
}

const KINDS: [&str; 9] = [
    "All kinds",
    "Pistols",
    "SMG",
    "Assault",
    "LMG",
    "Shotgun",
    "Sniper",
    "Launchers",
    "Special",
];

/// The picks as the match numbers its weapons, for the host's world and the
/// copy that runs ahead of it.
pub(crate) fn apply_zombies_guns(
    draft: Res<ui::GameSetupDraft>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    authority: Option<ResMut<net::AuthorityWorld>>,
    prediction: Option<ResMut<net::ClientPredictionState>>,
    mut found: Local<(u64, sim::ZombiesPicks)>,
) {
    let (Some(weapons), Some(mut authority)) = (weapons, authority) else {
        return;
    };
    let guns = &draft.zombies_guns;
    if weapons.is_changed() || found.0 != guns.revision {
        let number = |gun: &PickedGun| {
            let base = assets::FamilyKey::parse(&gun.key)
                .and_then(|key| weapons.0.weapon_families().find(&key)?.base);
            let id = base.map(Ok).unwrap_or_else(|| {
                crate::weapon_dispatch::resolve_give_id(&weapons.0, &gun.key, &[])
            });
            id.map_err(|_| diag::warn!(Console, "zombies guns: {} is not installed", gun.label))
                .ok()
        };
        let boxed: Vec<u32> = match guns.holds {
            BoxGuns::Map => Vec::new(),
            _ => guns.picks.iter().filter_map(number).collect(),
        };
        let picks = sim::ZombiesPicks {
            pistol: guns.pistol.as_ref().and_then(number),
            only: guns.holds == BoxGuns::Mine,
            boxed,
        };
        *found = (guns.revision, picks);
    }
    if *authority.0.zombies_picks() != found.1 {
        authority.0.set_zombies_picks(found.1.clone());
        diag::info!(Sim, "zombies guns: {:?}", found.1);
    }
    if let Some(mut prediction) = prediction
        && *prediction.0.world().zombies_picks() != found.1
    {
        prediction.0.world_mut().set_zombies_picks(found.1.clone());
    }
}

/// The games' buttons, the search and, for the box, the kinds.
fn narrow(ui: &mut egui::Ui, by: &mut Narrowed, choices: &[Choice], kinds: bool) {
    ui.horizontal_wrapped(|ui| {
        for (i, game) in WEAPON_GAMES.iter().enumerate() {
            let has = i == 0 || choices.iter().any(|c| c.game == Some(*game));
            if has && ui.selectable_label(by.game == i, *game).clicked() {
                by.game = i;
            }
        }
    });
    if kinds {
        ui.horizontal_wrapped(|ui| {
            for (i, kind) in KINDS.iter().enumerate() {
                if ui.selectable_label(by.kind == i, *kind).clicked() {
                    by.kind = i;
                }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("Search");
        ui.text_edit_singleline(&mut by.search);
    });
}

fn shown<'a>(by: &Narrowed, choices: &'a [Choice], kind: Option<&str>) -> Vec<&'a Choice> {
    let words: Vec<String> = by
        .search
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let game = (by.game > 0).then(|| WEAPON_GAMES[by.game]);
    choices
        .iter()
        .filter(|c| game.is_none_or(|g| c.game == Some(g)))
        .filter(|c| kind.is_none_or(|k| c.category == k))
        .filter(|c| {
            let text = format!("{} {} {}", c.label, c.key, c.category).to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .collect()
}

fn picked(choice: &Choice) -> PickedGun {
    PickedGun {
        key: choice.key.clone(),
        label: choice.label.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn zombies_guns_ui(
    mut contexts: EguiContexts,
    mut draft: ResMut<ui::GameSetupDraft>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    catalog: Option<Res<ui::ClassLoadoutCatalog>>,
    menu_strings: Option<Res<assets::LocalizeCatalog>>,
    mut by: Local<Narrowed>,
    mut known: Local<Option<(usize, bool, Vec<Choice>)>>,
) -> Result {
    let Some(mut page) = draft.zombies_guns.open else {
        return Ok(());
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return Ok(());
    };
    let ctx = ctx.clone();
    // In a match, its weapons; in the menu, every installed game's.
    let in_match = weapons.is_some();
    let registry = weapons
        .as_deref()
        .map(|w| w.0.clone())
        .or_else(|| catalog.as_deref().and_then(|c| c.resolver.0.clone()));
    if let Some(registry) = registry {
        let stamp = (registry.len(), in_match);
        if known
            .as_ref()
            .is_none_or(|(len, was, _)| (*len, *was) != stamp)
        {
            let names = if in_match {
                strings.as_deref().map(|s| &s.0)
            } else {
                menu_strings.as_deref()
            };
            let mut all = weapon_choices(&registry, names);
            all.retain(|choice| {
                choice.game.is_some() && (!left_out(choice) || choice.name.contains("ray gun"))
            });
            all.retain(|choice| !choice.key.contains("upgraded"));
            *known = Some((stamp.0, stamp.1, all));
        }
    }
    let choices: &[Choice] = known.as_ref().map_or(&[], |(_, _, all)| all);

    // Edits go to copies, so the menu is only built again for a change.
    let guns = &draft.zombies_guns;
    let (mut pistol, mut holds, mut picks) = (guns.pistol.clone(), guns.holds, guns.picks.clone());
    let mut open = true;
    let mut done = false;
    egui::Window::new("Zombies Guns")
        .open(&mut open)
        .default_pos([60.0, 60.0])
        .default_size([660.0, 520.0])
        .show(&ctx, |ui| {
            ui.horizontal(|ui| {
                for (which, name) in [
                    (ZombiesGunsPage::Pistol, "Starting pistol"),
                    (ZombiesGunsPage::Box, "Mystery box"),
                ] {
                    let text = egui::RichText::new(name).size(17.0);
                    if ui.selectable_label(page == which, text).clicked() {
                        page = which;
                    }
                }
            });
            ui.separator();
            if choices.is_empty() {
                ui.weak("The weapons are still loading.");
            }
            match page {
                ZombiesGunsPage::Pistol => {
                    ui.label("Click the pistol everyone starts with.");
                    narrow(ui, &mut by, choices, false);
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("zg_pistols")
                        .max_height(330.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if ui
                                .selectable_label(pistol.is_none(), "The map's own pistol")
                                .clicked()
                            {
                                pistol = None;
                            }
                            for choice in shown(&by, choices, Some("Pistols")) {
                                let on = pistol.as_ref().is_some_and(|gun| gun.key == choice.key);
                                if ui.selectable_label(on, &choice.label).clicked() {
                                    pistol = Some(picked(choice));
                                }
                            }
                        });
                }
                ZombiesGunsPage::Box => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("The box gives:");
                        for which in BoxGuns::ALL {
                            ui.radio_value(&mut holds, which, which.label());
                        }
                    });
                    if holds == BoxGuns::Mine && picks.is_empty() {
                        ui.weak("Nothing is picked yet, so the box keeps the map's own guns.");
                    }
                    ui.label("Tick the guns to put in it.");
                    narrow(ui, &mut by, choices, true);
                    let kind = (by.kind > 0).then(|| KINDS[by.kind]);
                    let list = shown(&by, choices, kind);
                    ui.horizontal(|ui| {
                        if ui.button(format!("Tick these {}", list.len())).clicked() {
                            for choice in &list {
                                if !picks.iter().any(|gun| gun.key == choice.key) {
                                    picks.push(picked(choice));
                                }
                            }
                        }
                        if ui.button("Untick these").clicked() {
                            picks.retain(|gun| !list.iter().any(|choice| choice.key == gun.key));
                        }
                        if ui.button("Untick all").clicked() {
                            picks.clear();
                        }
                        ui.strong(format!("{} picked", picks.len()));
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("zg_box")
                        .max_height(270.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for choice in list {
                                let at = picks.iter().position(|gun| gun.key == choice.key);
                                let mut on = at.is_some();
                                if ui.checkbox(&mut on, &choice.label).changed() {
                                    match at {
                                        Some(at) => {
                                            picks.remove(at);
                                        }
                                        None => picks.push(picked(choice)),
                                    }
                                }
                            }
                        });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                done = ui.button("Done").clicked();
                ui.weak("Saved as you go, and used on every Zombies map.");
            });
        });
    if done || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    let guns = &draft.zombies_guns;
    // Picking guns while the box is the map's own puts them beside those.
    if picks.len() > guns.picks.len() && holds == BoxGuns::Map {
        holds = BoxGuns::Both;
    }
    if pistol != guns.pistol || holds != guns.holds || picks != guns.picks {
        let guns = &mut draft.zombies_guns;
        (guns.pistol, guns.holds, guns.picks) = (pistol, holds, picks);
        guns.save();
    }
    let now = open.then_some(page);
    if draft.zombies_guns.open != now {
        draft.zombies_guns.open = now;
    }
    Ok(())
}
