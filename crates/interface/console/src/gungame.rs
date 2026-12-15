//! Gun Game's ladder, set by the player: an ordered list of weapon keys (the
//! same keys the spawn menu gives, `iw4:ak47`, `t5:ak74u`, ...) kept in
//! Settings/gungame.txt. The host resolves it against the match's weapons and
//! hands the sim its ladder (`SimState::set_gun_game_ladder`); an empty list
//! is the built-in MW2 ladder.
//!
//! Edited in the Gun Game Order window (`gungame edit`, the spawn menu's
//! SANDBOX tab, Options) or on the console (`gungame add|remove|move|clear|
//! preset|list`).

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::{ConsoleCommand, ConsoleLine, ConsoleRegistry, ConsoleSettings, ConsoleState};

#[derive(Resource)]
pub(crate) struct GunGameOrder {
    pub(crate) keys: Vec<String>,
    pub(crate) editor_open: bool,
    revision: u64,
    loaded: bool,
    /// (revision, weapons generation) the ladder was last resolved for.
    resolved_for: Option<(u64, u64)>,
    resolved: Vec<u32>,
    search: String,
    game: usize,
    status: String,
}

impl Default for GunGameOrder {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            editor_open: false,
            revision: 1,
            loaded: false,
            resolved_for: None,
            resolved: Vec::new(),
            search: String::new(),
            game: 0,
            status: String::new(),
        }
    }
}

const MAX_LADDER: usize = 60;

fn order_path() -> std::path::PathBuf {
    diag::home::settings().join("gungame.txt")
}

impl GunGameOrder {
    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Ok(text) = std::fs::read_to_string(order_path()) {
            self.keys = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned)
                .take(MAX_LADDER)
                .collect();
            self.revision += 1;
        }
    }

    fn changed(&mut self) {
        self.revision += 1;
        let mut text = String::from(
            "# jmod Gun Game ladder: one weapon per line, first to last.\n# Keys as the spawn menu gives them (iw4:ak47, t5:ak74u, t6:an94). Empty = built-in ladder.\n",
        );
        for key in &self.keys {
            text.push_str(key);
            text.push('\n');
        }
        let path = order_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, text) {
            self.status = format!("could not save {}: {e}", path.display());
        }
    }
}

pub(crate) fn register(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("gungame").usage(
        "gungame [edit|list|add <weapon>|remove <n>|move <from> <to>|clear|preset <classic|random|mw2|bo1|bo2|mw3|cod4|waw|pistols|snipers>] — Gun Game's ladder".to_owned(),
    ));
}

/// One gun the ladder can take.
#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub label: String,
    pub key: String,
    pub category: &'static str,
    pub game: Option<&'static str>,
}

/// Every primary and secondary family with a gun model, named as the spawn
/// menu names them.
pub(crate) fn weapon_choices(
    weapons: &assets::PreparedWeapons,
    strings: Option<&assets::PreparedLocalizedStrings>,
) -> Vec<Choice> {
    let mut out: Vec<Choice> = weapons
        .0
        .weapon_families()
        .offered()
        .filter(|family| matches!(family.slot, assets::FamilySlot::Primary | assets::FamilySlot::Secondary))
        .filter(|family| family.base.is_some_and(|id| weapons.0.gun_xmodel_of(id).is_some()))
        .map(|family| {
            let short = family.key.short();
            let key = family.display_key.trim_start_matches('@');
            let label = assets::extra_weapon_caption(family.key.namespace, &family.key.base)
                .map(str::to_owned)
                .or_else(|| strings.and_then(|s| s.0.text(key)).map(str::to_owned))
                .unwrap_or_else(|| short.split_once(':').map_or(short.as_str(), |(_, n)| n).to_ascii_uppercase());
            let game = crate::sandbox_menu::weapon_game(&short);
            Choice {
                label: match game {
                    Some(g) => format!("{label} ({g})"),
                    None => label,
                },
                key: short,
                category: crate::sandbox_menu::weapon_category(family.category),
                game,
            }
        })
        .collect();
    out.sort_by(|a, b| a.label.cmp(&b.label));
    out.dedup_by(|a, b| a.key == b.key);
    out
}

/// A ladder built the way Gun Game usually runs: rifles first, then SMGs,
/// machine guns, shotguns, snipers, pistols, and a launcher at the end.
fn preset(name: &str, choices: &[Choice], seed: u64) -> Option<Vec<String>> {
    if name == "classic" {
        return Some(sim::GUN_GAME_LADDER.iter().map(|s| (*s).to_owned()).collect());
    }
    let game = match name {
        "random" | "all" => None,
        "mw2" => Some("MW2"),
        "bo1" => Some("BO1"),
        "bo2" => Some("BO2"),
        "mw3" => Some("MW3"),
        "cod4" => Some("COD4"),
        "waw" => Some("WaW"),
        "pistols" | "snipers" => None,
        _ => return None,
    };
    let plan: &[(&str, usize)] = match name {
        "pistols" => &[("Pistols", 12)],
        "snipers" => &[("Sniper", 12)],
        _ => &[("Assault", 4), ("SMG", 4), ("LMG", 2), ("Shotgun", 2), ("Sniper", 2), ("Pistols", 2), ("Launchers", 1)],
    };
    let mut rng = seed | 1;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut out = Vec::new();
    for (category, count) in plan {
        let mut pool: Vec<&Choice> = choices
            .iter()
            .filter(|c| c.category == *category && game.is_none_or(|g| c.game == Some(g)))
            .collect();
        for _ in 0..*count {
            if pool.is_empty() {
                break;
            }
            let pick = (next() % pool.len() as u64) as usize;
            out.push(pool.swap_remove(pick).key.clone());
        }
    }
    (!out.is_empty()).then_some(out)
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(7, |d| d.as_nanos() as u64)
}

pub(crate) fn route_gungame_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut order: ResMut<GunGameOrder>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
) {
    order.ensure_loaded();
    for cmd in events.read() {
        if cmd.name != "gungame" {
            continue;
        }
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let msg = match args.as_slice() {
            [] | ["edit"] | ["open"] => {
                order.editor_open = !order.editor_open || args.first() == Some(&"open");
                format!("gun game order window {}", if order.editor_open { "open" } else { "closed" })
            }
            ["close"] => {
                order.editor_open = false;
                "gun game order window closed".into()
            }
            ["list"] => {
                if order.keys.is_empty() {
                    format!("gun game: the built-in ladder ({})", sim::GUN_GAME_LADDER.join(", "))
                } else {
                    let list: Vec<String> = order.keys.iter().enumerate().map(|(i, k)| format!("{}. {k}", i + 1)).collect();
                    format!("gun game: {}", list.join("  "))
                }
            }
            ["add", key] => {
                let known = weapons.as_deref().is_none_or(|w| crate::weapon_dispatch::resolve_give_id(&w.0, key, &[]).is_ok());
                if !known {
                    format!("gungame add: unknown weapon `{key}`")
                } else if order.keys.len() >= MAX_LADDER {
                    format!("gungame add: the ladder holds {MAX_LADDER} guns")
                } else {
                    order.keys.push((*key).to_owned());
                    order.changed();
                    format!("gun game: {key} is gun {}", order.keys.len())
                }
            }
            ["remove", n] => match n.parse::<usize>() {
                Ok(n) if (1..=order.keys.len()).contains(&n) => {
                    let gone = order.keys.remove(n - 1);
                    order.changed();
                    format!("gun game: removed {gone}")
                }
                _ => "gungame remove <position>".into(),
            },
            ["move", from, to] => match (from.parse::<usize>(), to.parse::<usize>()) {
                (Ok(a), Ok(b)) if (1..=order.keys.len()).contains(&a) && (1..=order.keys.len()).contains(&b) => {
                    let key = order.keys.remove(a - 1);
                    order.keys.insert(b - 1, key);
                    order.changed();
                    format!("gun game: moved to {b}")
                }
                _ => "gungame move <from> <to>".into(),
            },
            ["clear"] => {
                order.keys.clear();
                order.changed();
                "gun game: back to the built-in ladder".into()
            }
            ["preset", name] => {
                let choices = weapons.as_deref().map(|w| weapon_choices(w, strings.as_deref())).unwrap_or_default();
                match preset(name, &choices, seed()) {
                    Some(keys) => {
                        order.keys = keys;
                        order.changed();
                        format!("gun game: {} guns from the {name} preset", order.keys.len())
                    }
                    None if choices.is_empty() && *name != "classic" => "gungame preset: weapons are not loaded yet".into(),
                    None => format!("gungame preset: no preset `{name}`"),
                }
            }
            _ => "usage: gungame [edit|list|add <weapon>|remove <n>|move <from> <to>|clear|preset <name>]".into(),
        };
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, settings.log_capacity);
    }
}

/// The host's ladder into the match: the authority world, and the local
/// prediction copy so the host's own spawns agree with it.
pub(crate) fn apply_gun_game_ladder(
    mut order: ResMut<GunGameOrder>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    authority: Option<ResMut<net::AuthorityWorld>>,
    prediction: Option<ResMut<net::ClientPredictionState>>,
    mut generation: Local<u64>,
) {
    order.ensure_loaded();
    let (Some(weapons), Some(mut authority)) = (weapons, authority) else {
        return;
    };
    if weapons.is_changed() {
        *generation += 1;
    }
    let key = (order.revision, *generation);
    if order.resolved_for != Some(key) {
        let mut ids = Vec::new();
        let mut missing = Vec::new();
        for raw in &order.keys {
            let base = assets::FamilyKey::parse(raw)
                .and_then(|k| weapons.0.weapon_families().find(&k).and_then(|f| f.base));
            match base.map(Ok).unwrap_or_else(|| crate::weapon_dispatch::resolve_give_id(&weapons.0, raw, &[])) {
                Ok(id) => ids.push(id),
                Err(_) => missing.push(raw.clone()),
            }
        }
        if !missing.is_empty() {
            diag::warn!(Console, "gun game: not in this match's weapons, skipped: {}", missing.join(", "));
        }
        order.resolved = ids;
        order.resolved_for = Some(key);
    }
    if authority.0.gun_game_ladder() != order.resolved.as_slice() {
        authority.0.set_gun_game_ladder(&order.resolved);
        diag::info!(Sim, "gun game: ladder of {} guns set by the host", authority.0.gun_game_ladder().len());
    }
    if let Some(mut prediction) = prediction
        && prediction.0.world().gun_game_ladder() != order.resolved.as_slice()
    {
        prediction.0.world_mut().set_gun_game_ladder(&order.resolved);
    }
}

pub(crate) fn gungame_ui(
    mut contexts: EguiContexts,
    mut order: ResMut<GunGameOrder>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    mut choices_cache: Local<Option<(usize, Vec<Choice>)>>,
) -> Result {
    if !order.editor_open {
        return Ok(());
    }
    let Ok(ctx) = contexts.ctx_mut() else { return Ok(()) };
    let ctx = ctx.clone();
    let choices: &[Choice] = match weapons.as_deref() {
        Some(w) => {
            let stamp = w.0.len();
            if choices_cache.as_ref().is_none_or(|(s, _)| *s != stamp) {
                *choices_cache = Some((stamp, weapon_choices(w, strings.as_deref())));
            }
            choices_cache.as_ref().map_or(&[], |(_, c)| c.as_slice())
        }
        None => &[],
    };
    let label_of = |key: &str| {
        choices
            .iter()
            .find(|c| c.key == key)
            .map_or_else(|| key.to_owned(), |c| c.label.clone())
    };
    let mut open = true;
    let mut changed = false;
    egui::Window::new("Gun Game Order")
        .open(&mut open)
        .default_pos([60.0, 70.0])
        .default_size([620.0, 460.0])
        .show(&ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Presets:");
                for (label, name) in [
                    ("Classic MW2", "classic"),
                    ("Random (all games)", "random"),
                    ("MW2", "mw2"),
                    ("BO1", "bo1"),
                    ("BO2", "bo2"),
                    ("MW3", "mw3"),
                    ("COD4", "cod4"),
                    ("WaW", "waw"),
                    ("Pistols", "pistols"),
                    ("Snipers", "snipers"),
                ] {
                    if ui.small_button(label).clicked() {
                        match preset(name, choices, seed()) {
                            Some(keys) => {
                                order.keys = keys;
                                changed = true;
                            }
                            None => order.status = format!("no {label} guns loaded"),
                        }
                    }
                }
            });
            ui.separator();
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui.strong(if order.keys.is_empty() {
                    "Ladder: built-in (add guns to make your own)".to_owned()
                } else {
                    format!("Ladder: {} guns", order.keys.len())
                });
                egui::ScrollArea::vertical().id_salt("gg_ladder").max_height(330.0).show(ui, |ui| {
                    let mut action: Option<(usize, i32)> = None;
                    for (i, key) in order.keys.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{:>2}.", i + 1));
                            if ui.small_button("▲").clicked() {
                                action = Some((i, -1));
                            }
                            if ui.small_button("▼").clicked() {
                                action = Some((i, 1));
                            }
                            if ui.small_button("✕").clicked() {
                                action = Some((i, 0));
                            }
                            ui.label(label_of(key));
                        });
                    }
                    if order.keys.is_empty() {
                        for name in sim::GUN_GAME_LADDER {
                            ui.weak(name);
                        }
                    }
                    if let Some((i, dir)) = action {
                        if dir == 0 {
                            order.keys.remove(i);
                        } else {
                            let j = i as i32 + dir;
                            if (0..order.keys.len() as i32).contains(&j) {
                                order.keys.swap(i, j as usize);
                            }
                        }
                        changed = true;
                    }
                });
                if !order.keys.is_empty() && ui.button("Clear (built-in ladder)").clicked() {
                    order.keys.clear();
                    changed = true;
                }
                let ui = &mut cols[1];
                ui.strong("Add a gun");
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.text_edit_singleline(&mut order.search);
                });
                ui.horizontal_wrapped(|ui| {
                    for (i, game) in crate::sandbox_menu::WEAPON_GAMES.iter().enumerate() {
                        if ui.selectable_label(order.game == i, *game).clicked() {
                            order.game = i;
                        }
                    }
                });
                let words: Vec<String> = order.search.to_lowercase().split_whitespace().map(str::to_owned).collect();
                let game = (order.game > 0).then(|| crate::sandbox_menu::WEAPON_GAMES[order.game]);
                egui::ScrollArea::vertical().id_salt("gg_pick").max_height(300.0).show(ui, |ui| {
                    if choices.is_empty() {
                        ui.weak("Weapons load with a match: open this in game to pick from every gun.");
                    }
                    for choice in choices
                        .iter()
                        .filter(|c| game.is_none_or(|g| c.game == Some(g)))
                        .filter(|c| {
                            let hay = format!("{} {} {}", c.label, c.key, c.category).to_lowercase();
                            words.iter().all(|w| hay.contains(w.as_str()))
                        })
                    {
                        ui.horizontal(|ui| {
                            if ui.small_button("+").clicked() && order.keys.len() < MAX_LADDER {
                                order.keys.push(choice.key.clone());
                                changed = true;
                            }
                            ui.label(&choice.label);
                            ui.weak(choice.category);
                        });
                    }
                });
            });
            ui.separator();
            ui.weak("Saved as you go. The host's ladder is the one a match uses; a knife kill sends the victim down one gun.");
            if !order.status.is_empty() {
                ui.weak(order.status.clone());
            }
        });
    if changed {
        order.keys.truncate(MAX_LADDER);
        order.changed();
    }
    if !open {
        order.editor_open = false;
    }
    Ok(())
}
