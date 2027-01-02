//! Gun Game's ladder. Game Setup picks the order (Classic, Random, one
//! game's guns, Pistols first, ..., or the player's own list) and how many
//! guns it has (`ui::GunGameSetup`, saved under Settings/); the host builds
//! the match's ladder from those when its weapons load and hands it to the
//! sim (`SimState::set_gun_game_ladder`). Drawn orders roll again each match.
//!
//! The Gun Game window (`gungame edit`, Game Setup's PICK & ORDER GUNS, the
//! spawn menu's SANDBOX tab) sets the same things and edits the own list;
//! so does the console (`gungame order|count|extras|add|remove|move|clear|
//! list|reroll`).

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use ui::{GunOrder, MAX_GUNS};

use crate::{ConsoleCommand, ConsoleLine, ConsoleRegistry, ConsoleSettings, ConsoleState};

#[derive(Resource)]
pub(crate) struct GunGameOrder {
    /// Mirrors `GunGameSetup::editor_open`, for the cursor and input code.
    pub(crate) editor_open: bool,
    /// (settings revision, weapons generation, reroll) the ladder was last
    /// built for.
    resolved_for: Option<(u64, u64, u64)>,
    resolved: Vec<u32>,
    /// The match's ladder as weapon keys, for `gungame list` and the window.
    ladder: Vec<String>,
    reroll: u64,
    search: String,
    game: usize,
    status: String,
}

impl Default for GunGameOrder {
    fn default() -> Self {
        Self {
            editor_open: false,
            resolved_for: None,
            resolved: Vec::new(),
            ladder: Vec::new(),
            reroll: 0,
            search: String::new(),
            game: 0,
            status: String::new(),
        }
    }
}

pub(crate) fn register(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("gungame").usage(
        "gungame [edit|list|reroll|order <classic|random|mw2|cod4|waw|bo1|mw3|bo2|snipers|pistols|custom>|presets [count]|count <n>|extras <on|off>|add <weapon>|remove <n>|move <from> <to>|clear] — Gun Game's ladder".to_owned(),
    ));
}

/// One gun the ladder can take.
#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub label: String,
    /// The name without its game, for keeping one of each gun in a ladder
    /// (WaW's and BO1's Ray Gun are the same gun).
    pub name: String,
    pub key: String,
    pub category: &'static str,
    pub game: Option<&'static str>,
    /// Where the weapon catalog lists it: the order within a kind.
    pub rank: usize,
}

/// Every primary and secondary family with a gun model, named as the spawn
/// menu names them.
pub(crate) fn weapon_choices(
    weapons: &assets::WeaponRegistry,
    strings: Option<&assets::LocalizeCatalog>,
) -> Vec<Choice> {
    let mut out: Vec<Choice> = weapons
        .weapon_families()
        .offered()
        .filter(|family| matches!(family.slot, assets::FamilySlot::Primary | assets::FamilySlot::Secondary))
        .filter(|family| family.base.is_some_and(|id| weapons.gun_xmodel_of(id).is_some()))
        .enumerate()
        .map(|(rank, family)| {
            let short = family.key.short();
            let key = family.display_key.trim_start_matches('@');
            let label = assets::extra_weapon_caption(family.key.namespace, &family.key.base)
                .map(str::to_owned)
                .or_else(|| strings.and_then(|s| s.text(key)).map(str::to_owned))
                .unwrap_or_else(|| short.split_once(':').map_or(short.as_str(), |(_, n)| n).to_ascii_uppercase());
            let game = crate::sandbox_menu::weapon_game(&short);
            Choice {
                name: label.trim().to_ascii_lowercase(),
                label: match game {
                    Some(g) => format!("{label} ({g})"),
                    None => label,
                },
                key: short,
                category: crate::sandbox_menu::weapon_category(family.category),
                game,
                rank,
            }
        })
        .collect();
    // CoD Online's edition draws its ladders from its own guns only.
    if diag::edition::is_cod_online() {
        out.retain(|choice| choice.key.starts_with("codol:"));
    }
    out.sort_by(|a, b| a.label.cmp(&b.label));
    out.dedup_by(|a, b| a.key == b.key);
    out
}

/// Guns the built-in orders leave out: Pack-a-Punched guns, ballistic
/// knives (not working yet), anything that is not a gun, and WaW's and
/// BO2's Ray Gun (BO1's is the one kept).
pub(crate) fn left_out(choice: &Choice) -> bool {
    let key = choice.key.to_ascii_lowercase();
    ["upgraded", "ballistic", "semtex", "explosive_bolt"].iter().any(|word| key.contains(word))
        || matches!(key.as_str(), "t4:ray_gun_zm" | "t6:ray_gun_zm")
}

/// Whether `choice` can be in a built-in order's ladder: one game's guns
/// (with its campaign and zombies guns when `extras`), or every game's.
fn drawable(order: GunOrder, extras: bool, choice: &Choice) -> bool {
    let Some(game) = choice.game else { return false };
    if left_out(choice) {
        return false;
    }
    // Campaign and zombies groups are named "<game> <kind>".
    let extra = game.contains(' ');
    match order {
        GunOrder::Game(want) => {
            game == want.group()
                || (extras && game.strip_prefix(want.group()).is_some_and(|rest| rest.starts_with(' ')))
        }
        _ => extras || !extra,
    }
}

/// The games in the order the built-in lists take them.
const GAME_ORDER: [&str; 8] = ["MW2", "COD4", "WaW", "BO1", "MW3", "BO2", "CoDOL", "NX1"];

fn game_rank(choice: &Choice) -> usize {
    let game = choice.game.unwrap_or("");
    let base = game.split(' ').next().unwrap_or(game);
    // A game's own guns before its campaign and zombies ones.
    GAME_ORDER.iter().position(|g| *g == base).unwrap_or(GAME_ORDER.len()) * 2 + usize::from(game.contains(' '))
}

/// `q` of `pool`, spread evenly from its first to its last.
fn spread<T: Clone>(pool: &[T], q: usize) -> Vec<T> {
    match (pool.len(), q) {
        (_, 0) | (0, _) => Vec::new(),
        (n, q) if q >= n => pool.to_vec(),
        (_, 1) => vec![pool[0].clone()],
        (n, q) => (0..q).map(|i| pool[(i * (n - 1) + (q - 1) / 2) / (q - 1)].clone()).collect(),
    }
}

/// A built-in order's ladder of up to `count` guns: each kind's share in
/// the order's shape (pistols first, ..., a launcher last), never the same
/// gun twice. Random (`seed`) draws the guns of each kind at random; the
/// others always give the same list, spread across each kind's guns.
fn built_ladder(order: GunOrder, extras: bool, choices: &[Choice], count: usize, seed: Option<u64>) -> Vec<String> {
    let (plan, launcher): (&[(&str, usize)], bool) = match order {
        GunOrder::Snipers => (&[("Sniper", 1)], false),
        GunOrder::Pistols => (&[("Pistols", 1)], false),
        _ => (
            &[("Pistols", 2), ("SMG", 4), ("Shotgun", 2), ("Assault", 4), ("LMG", 2), ("Sniper", 2)],
            true,
        ),
    };
    // One of each gun, by name: the first game's, in catalog order.
    let mut sorted: Vec<&Choice> = choices.iter().filter(|c| drawable(order, extras, c)).collect();
    sorted.sort_by_key(|c| (game_rank(c), c.rank));
    let mut seen = std::collections::HashSet::new();
    sorted.retain(|c| seen.insert(c.name.clone()));
    let pool_of = |category: &str| -> Vec<&Choice> { sorted.iter().copied().filter(|c| c.category == category).collect() };
    let pools: Vec<Vec<&Choice>> = plan.iter().map(|(category, _)| pool_of(category)).collect();
    let launchers = if launcher { pool_of("Launchers") } else { Vec::new() };
    let with_launcher = launcher && count >= 4 && !launchers.is_empty();
    let n = count - usize::from(with_launcher);
    let weight: usize = plan.iter().map(|(_, w)| w).sum();
    let mut quota: Vec<usize> = plan.iter().map(|(_, w)| n * w / weight).collect();
    let mut left = n - quota.iter().sum::<usize>();
    for (q, pool) in quota.iter_mut().zip(&pools) {
        if *q > pool.len() {
            left += *q - pool.len();
            *q = pool.len();
        }
    }
    while left > 0 {
        let mut gave = false;
        for (q, pool) in quota.iter_mut().zip(&pools) {
            if left > 0 && *q < pool.len() {
                *q += 1;
                left -= 1;
                gave = true;
            }
        }
        if !gave {
            break;
        }
    }
    let mut rng = seed.unwrap_or(1) | 1;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut draw = |pool: &[&Choice], q: usize| -> Vec<String> {
        if seed.is_none() {
            return spread(pool, q).into_iter().map(|c| c.key.clone()).collect();
        }
        let mut pool = pool.to_vec();
        (0..q.min(pool.len()))
            .map(|_| {
                let pick = (next() % pool.len() as u64) as usize;
                pool.swap_remove(pick).key.clone()
            })
            .collect()
    };
    let mut out = Vec::new();
    for (pool, q) in pools.iter().zip(quota) {
        out.extend(draw(pool, q));
    }
    if with_launcher {
        out.extend(draw(&launchers, 1));
    }
    out
}

/// Every built-in order's list at `count` guns, with and without the
/// campaign and zombies guns, by name: for checking them.
fn presets_report(choices: &[Choice], count: usize) -> String {
    use std::fmt::Write;
    let label = |key: &str| choices.iter().find(|c| c.key == key).map_or_else(|| key.to_owned(), |c| c.label.clone());
    let mut out = format!("Gun Game presets at {count} guns\n");
    for order in GunOrder::ALL {
        if order == GunOrder::Custom {
            continue;
        }
        for extras in [false, true] {
            if !order.uses_extras() && extras {
                continue;
            }
            let setup = ui::GunGameSetup::blank(order, count as u8, extras);
            let keys = ladder_keys(&setup, choices, 12345);
            let _ = writeln!(
                out,
                "\n## {}{} ({} guns{})",
                order.label(),
                if !order.uses_extras() { "" } else if extras { ", campaign & zombies on" } else { ", campaign & zombies off" },
                keys.len(),
                if order.is_drawn() { ", one example draw" } else { "" }
            );
            for (i, key) in keys.iter().enumerate() {
                let key = if order == GunOrder::Classic { classic_key(key, choices) } else { key.clone() };
                let _ = writeln!(out, "{:>2}. {}  [{}]", i + 1, label(&key), key);
            }
        }
    }
    out
}

/// The ladder Game Setup's choices give, as weapon keys.
pub(crate) fn ladder_keys(setup: &ui::GunGameSetup, choices: &[Choice], seed: u64) -> Vec<String> {
    let count = usize::from(setup.count).clamp(1, MAX_GUNS);
    // CoD Online's edition has no MW2 ladder or other games' lists: those
    // orders take its own guns in the built-in shape, and an own list keeps
    // only its CoD Online guns.
    if diag::edition::is_cod_online() {
        let own: Vec<String> = match setup.order {
            GunOrder::Custom => setup.keys.iter().filter(|key| key.starts_with("codol:")).take(count).cloned().collect(),
            _ => Vec::new(),
        };
        match setup.order {
            GunOrder::Custom if !own.is_empty() => return own,
            GunOrder::Classic | GunOrder::Game(_) | GunOrder::Custom => {
                return built_ladder(GunOrder::Classic, false, choices, count, None);
            }
            _ => {}
        }
    }
    match setup.order {
        GunOrder::Custom if !setup.keys.is_empty() => setup.keys.iter().take(count).cloned().collect(),
        GunOrder::Classic | GunOrder::Custom => {
            spread(&sim::GUN_GAME_LADDER, count).into_iter().map(str::to_owned).collect()
        }
        GunOrder::Random => built_ladder(GunOrder::Random, setup.extras, choices, count, Some(seed)),
        order => built_ladder(order, setup.extras, choices, count, None),
    }
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(7, |d| d.as_nanos() as u64)
}

pub(crate) fn route_gungame_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut order: ResMut<GunGameOrder>,
    mut draft: ResMut<ui::GameSetupDraft>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    (catalog, menu_strings): (Option<Res<ui::ClassLoadoutCatalog>>, Option<Res<assets::LocalizeCatalog>>),
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
) {
    for cmd in events.read() {
        if cmd.name != "gungame" {
            continue;
        }
        let setup = &mut draft.gun_game;
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let msg = match args.as_slice() {
            [] | ["edit"] | ["open"] => {
                setup.editor_open = !setup.editor_open || args.first() == Some(&"open");
                format!("gun game window {}", if setup.editor_open { "open" } else { "closed" })
            }
            ["close"] => {
                setup.editor_open = false;
                "gun game window closed".into()
            }
            ["list"] => {
                let list: Vec<String> =
                    order.ladder.iter().enumerate().map(|(i, k)| format!("{}. {k}", i + 1)).collect();
                format!(
                    "gun game: {} ({} guns asked): {}",
                    setup.order.label(),
                    setup.count,
                    if list.is_empty() { "no match ladder yet".to_owned() } else { list.join("  ") }
                )
            }
            ["presets"] | ["presets", _] => {
                let registry = weapons
                    .as_deref()
                    .map(|w| w.0.clone())
                    .or_else(|| catalog.as_deref().and_then(|c| c.resolver.0.clone()));
                match registry {
                    Some(registry) => {
                        let count = args.get(1).and_then(|n| n.parse::<usize>().ok()).unwrap_or(usize::from(setup.count));
                        let choices = weapon_choices(&registry, menu_strings.as_deref());
                        let path = diag::home::settings().join("..").join("Logs").join("gungame_presets.txt");
                        let text = presets_report(&choices, count.clamp(1, MAX_GUNS));
                        match std::fs::write(&path, &text) {
                            Ok(()) => format!("gun game: every preset's list written to {}", path.display()),
                            Err(error) => format!("gungame presets: {error}"),
                        }
                    }
                    None => "gungame presets: no weapons loaded yet".into(),
                }
            }
            ["reroll"] => {
                order.reroll += 1;
                "gun game: drawing the ladder again".into()
            }
            ["order" | "preset", name] => match GunOrder::from_token(name) {
                Some(picked) => {
                    setup.order = picked;
                    setup.save_setup();
                    format!("gun game: order {}", picked.label())
                }
                None => format!("gungame order: no order `{name}`"),
            },
            ["count", n] => match n.parse::<usize>() {
                Ok(n) if (1..=MAX_GUNS).contains(&n) => {
                    setup.count = n as u8;
                    setup.save_setup();
                    format!("gun game: {n} guns")
                }
                _ => format!("gungame count <1-{MAX_GUNS}>"),
            },
            ["extras", on] => {
                setup.extras = matches!(*on, "on" | "1" | "true" | "yes");
                setup.save_setup();
                format!("gun game: campaign and zombies guns {}", if setup.extras { "on" } else { "off" })
            }
            ["add", key] => {
                let known = weapons.as_deref().is_none_or(|w| crate::weapon_dispatch::resolve_give_id(&w.0, key, &[]).is_ok());
                if !known {
                    format!("gungame add: unknown weapon `{key}`")
                } else if setup.keys.len() >= MAX_GUNS {
                    format!("gungame add: the list holds {MAX_GUNS} guns")
                } else {
                    setup.keys.push((*key).to_owned());
                    setup.order = GunOrder::Custom;
                    setup.save_list();
                    setup.save_setup();
                    format!("gun game: {key} is gun {} of your list", setup.keys.len())
                }
            }
            ["remove", n] => match n.parse::<usize>() {
                Ok(n) if (1..=setup.keys.len()).contains(&n) => {
                    let gone = setup.keys.remove(n - 1);
                    setup.save_list();
                    format!("gun game: removed {gone}")
                }
                _ => "gungame remove <position>".into(),
            },
            ["move", from, to] => match (from.parse::<usize>(), to.parse::<usize>()) {
                (Ok(a), Ok(b)) if (1..=setup.keys.len()).contains(&a) && (1..=setup.keys.len()).contains(&b) => {
                    let key = setup.keys.remove(a - 1);
                    setup.keys.insert(b - 1, key);
                    setup.save_list();
                    format!("gun game: moved to {b}")
                }
                _ => "gungame move <from> <to>".into(),
            },
            ["clear"] => {
                setup.keys.clear();
                setup.save_list();
                "gun game: your list is empty".into()
            }
            _ => "usage: gungame [edit|list|reroll|order <name>|count <n>|extras <on|off>|add <weapon>|remove <n>|move <from> <to>|clear]".into(),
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
    draft: Res<ui::GameSetupDraft>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    authority: Option<ResMut<net::AuthorityWorld>>,
    prediction: Option<ResMut<net::ClientPredictionState>>,
    mut generation: Local<u64>,
) {
    let setup = &draft.gun_game;
    // Zombies' window takes the mouse and keys the same way.
    let open = setup.editor_open || draft.zombies_guns.open.is_some();
    if order.editor_open != open {
        order.editor_open = open;
    }
    let (Some(weapons), Some(mut authority)) = (weapons, authority) else {
        return;
    };
    if weapons.is_changed() {
        *generation += 1;
    }
    let key = (setup.revision, *generation, order.reroll);
    if order.resolved_for != Some(key) {
        let choices = weapon_choices(&weapons.0, strings.as_deref().map(|s| &s.0));
        let keys = ladder_keys(setup, &choices, seed());
        let mut ids = Vec::new();
        let mut kept = Vec::new();
        let mut missing = Vec::new();
        for raw in &keys {
            let base = assets::FamilyKey::parse(raw)
                .and_then(|k| weapons.0.weapon_families().find(&k).and_then(|f| f.base));
            match base.map(Ok).unwrap_or_else(|| crate::weapon_dispatch::resolve_give_id(&weapons.0, raw, &[])) {
                Ok(id) => {
                    ids.push(id);
                    kept.push(raw.clone());
                }
                Err(_) => missing.push(raw.clone()),
            }
        }
        if !missing.is_empty() {
            diag::warn!(Console, "gun game: not in this match's weapons, skipped: {}", missing.join(", "));
        }
        diag::info!(
            Console,
            "gun game: {} order, {} of {} guns: {}",
            setup.order.label(),
            kept.len(),
            setup.count,
            kept.join(", ")
        );
        order.resolved = ids;
        order.ladder = kept;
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn gungame_ui(
    mut contexts: EguiContexts,
    mut order: ResMut<GunGameOrder>,
    mut draft: ResMut<ui::GameSetupDraft>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    catalog: Option<Res<ui::ClassLoadoutCatalog>>,
    menu_strings: Option<Res<assets::LocalizeCatalog>>,
    mut choices_cache: Local<Option<(usize, bool, Vec<Choice>)>>,
) -> Result {
    if !draft.gun_game.editor_open {
        return Ok(());
    }
    let Ok(ctx) = contexts.ctx_mut() else { return Ok(()) };
    let ctx = ctx.clone();
    // In a match, its weapons; in the menu, every installed game's (the
    // Create-a-Class catalog's).
    let in_match = weapons.is_some();
    let registry = weapons
        .as_deref()
        .map(|w| w.0.clone())
        .or_else(|| catalog.as_deref().and_then(|c| c.resolver.0.clone()));
    let choices: &[Choice] = match registry {
        Some(registry) => {
            let stamp = registry.len();
            if choices_cache.as_ref().is_none_or(|(s, m, _)| *s != stamp || *m != in_match) {
                let names = if in_match {
                    strings.as_deref().map(|s| &s.0)
                } else {
                    menu_strings.as_deref()
                };
                *choices_cache = Some((stamp, in_match, weapon_choices(&registry, names)));
            }
            choices_cache.as_ref().map_or(&[], |(_, _, c)| c.as_slice())
        }
        None => &[],
    };
    let label_of = |key: &str| {
        choices
            .iter()
            .find(|c| c.key == key)
            .map_or_else(|| key.to_owned(), |c| c.label.clone())
    };
    // Edits go to a copy, so Game Setup only rebuilds when something changed.
    let mut setup_changed = false;
    let mut list_changed = false;
    let mut list = std::mem::take(&mut draft.bypass_change_detection().gun_game.keys);
    let old_len = list.len();
    let (mut picked, mut count, mut extras) =
        (draft.gun_game.order, usize::from(draft.gun_game.count), draft.gun_game.extras);
    let mut open = true;
    egui::Window::new("Gun Game")
        .open(&mut open)
        .default_pos([60.0, 70.0])
        .default_size([640.0, 500.0])
        .show(&ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Guns in the ladder:");
                if ui.add(egui::Slider::new(&mut count, 1..=MAX_GUNS)).changed() {
                    setup_changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Order:");
                for candidate in GunOrder::ALL {
                    if ui.selectable_label(picked == candidate, candidate.label()).clicked() && picked != candidate {
                        picked = candidate;
                        setup_changed = true;
                    }
                }
            });
            if picked.uses_extras()
                && ui.checkbox(&mut extras, "Campaign & zombies guns too").changed()
            {
                setup_changed = true;
            }
            ui.weak(match picked {
                GunOrder::Classic => "MW2's own ladder, first to last.",
                GunOrder::Custom => "Your list below, first to last.",
                GunOrder::Random => "Drawn fresh every match, pistols first. Copy one into your list below to reorder it.",
                _ => "The same list every match, pistols first. Copy it into your list below to reorder it.",
            });
            ui.horizontal(|ui| {
                let copy = if picked.is_drawn() { "Copy a draw into my list" } else { "Copy this list into my list" };
                if picked.uses_extras() && !choices.is_empty() && ui.button(copy).clicked() {
                    let preview = ui::GunGameSetup::blank(picked, count as u8, extras);
                    list = ladder_keys(&preview, choices, seed());
                    list_changed = true;
                }
                if picked == GunOrder::Classic && ui.button("Copy Classic into my list").clicked() {
                    list = spread(&sim::GUN_GAME_LADDER, count)
                        .into_iter()
                        .map(|name| classic_key(name, choices))
                        .collect();
                    list_changed = true;
                }
            });
            if in_match && !order.ladder.is_empty() {
                ui.collapsing(format!("This match's ladder ({} guns)", order.ladder.len()), |ui| {
                    for (i, key) in order.ladder.iter().enumerate() {
                        ui.label(format!("{:>2}. {}", i + 1, label_of(key)));
                    }
                });
            }
            ui.separator();
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui.strong(if list.is_empty() {
                    "My list: empty (add guns on the right)".to_owned()
                } else {
                    format!("My list: {} guns", list.len())
                });
                egui::ScrollArea::vertical().id_salt("gg_ladder").max_height(280.0).show(ui, |ui| {
                    let mut action: Option<(usize, i32)> = None;
                    for (i, key) in list.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{:>2}.", i + 1));
                            if ui.small_button("Up").clicked() {
                                action = Some((i, -1));
                            }
                            if ui.small_button("Down").clicked() {
                                action = Some((i, 1));
                            }
                            if ui.small_button("Remove").clicked() {
                                action = Some((i, 0));
                            }
                            let text = label_of(key);
                            if i >= count {
                                ui.weak(format!("{text} (past the gun count)"));
                            } else {
                                ui.label(text);
                            }
                        });
                    }
                    if let Some((i, dir)) = action {
                        if dir == 0 {
                            list.remove(i);
                        } else {
                            let j = i as i32 + dir;
                            if (0..list.len() as i32).contains(&j) {
                                list.swap(i, j as usize);
                            }
                        }
                        list_changed = true;
                    }
                });
                if !list.is_empty() && ui.button("Clear my list").clicked() {
                    list.clear();
                    list_changed = true;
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
                egui::ScrollArea::vertical().id_salt("gg_pick").max_height(260.0).show(ui, |ui| {
                    if choices.is_empty() {
                        ui.weak("The weapons are still loading.");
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
                            if ui.small_button("+").clicked() && list.len() < MAX_GUNS {
                                list.push(choice.key.clone());
                                list_changed = true;
                            }
                            ui.label(&choice.label);
                            ui.weak(choice.category);
                        });
                    }
                });
            });
            ui.separator();
            ui.weak("Saved as you go. Adding or reordering guns switches the order to My list. The host's settings are the ones a match uses; a knife kill sends the victim down one gun.");
            if !order.status.is_empty() {
                ui.weak(order.status.clone());
            }
        });
    // Esc closes the window (the menu behind it takes no input meanwhile).
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    // Put the list back without a change unless one was made.
    draft.bypass_change_detection().gun_game.keys = list;
    if list_changed {
        let len = draft.gun_game.keys.len();
        draft.gun_game.save_list();
        // Editing the list plays it; adding guns past the count raises it.
        if len > 0 {
            picked = GunOrder::Custom;
        }
        if len > old_len && len > count {
            count = len;
        }
        setup_changed = true;
    }
    if setup_changed {
        let guns = &mut draft.gun_game;
        guns.order = picked;
        guns.count = count.clamp(1, MAX_GUNS) as u8;
        guns.extras = extras;
        guns.save_setup();
    }
    if order.status != draft.gun_game.status {
        order.status.clone_from(&draft.gun_game.status);
    }
    if !open {
        draft.gun_game.editor_open = false;
    }
    Ok(())
}

/// A Classic ladder entry (`ak47_mp`) as the list's key for that gun
/// (`iw4:ak47`) when the weapons have it.
fn classic_key(name: &str, choices: &[Choice]) -> String {
    let key = format!("iw4:{}", name.trim_end_matches("_mp"));
    if choices.iter().any(|c| c.key == key) { key } else { name.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gun(key: &str, category: &'static str, game: &'static str, rank: usize) -> Choice {
        Choice {
            label: key.to_owned(),
            name: key.split_once(':').map_or(key, |(_, n)| n).to_owned(),
            key: key.to_owned(),
            category,
            game: Some(game),
            rank,
        }
    }

    fn pool() -> Vec<Choice> {
        let mut out = Vec::new();
        for (i, category) in ["Assault", "SMG", "LMG", "Shotgun", "Sniper", "Pistols", "Launchers"].iter().enumerate() {
            for n in 0..6 {
                out.push(gun(&format!("iw4:{category}{n}"), category, "MW2", out.len()));
                out.push(gun(&format!("t5:{category}B{n}"), category, if i % 2 == 0 { "BO1" } else { "BO1 Zombies" }, out.len()));
            }
        }
        out
    }

    #[test]
    fn ladders_hold_the_count_start_with_a_pistol_and_end_with_a_launcher() {
        let choices = pool();
        for count in [5, 12, 18, 30] {
            for seed in [None, Some(42)] {
                let ladder = built_ladder(GunOrder::Random, true, &choices, count, seed);
                assert_eq!(ladder.len(), count);
                assert!(ladder[0].contains("Pistols"), "{ladder:?}");
                assert!(ladder.last().unwrap().contains("Launchers"));
                let mut seen = ladder.clone();
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), count, "no gun twice");
            }
        }
    }

    #[test]
    fn game_lists_are_the_same_every_match() {
        let game = GunOrder::Game(ui::GunGameGame::Mw2);
        assert_eq!(built_ladder(game, false, &pool(), 18, None), built_ladder(game, false, &pool(), 18, None));
    }

    #[test]
    fn by_game_keeps_to_that_game_and_its_extras_only_when_asked() {
        let choices = pool();
        let game = GunOrder::Game(ui::GunGameGame::Bo1);
        let plain = built_ladder(game, false, &choices, 60, None);
        assert!(plain.iter().all(|k| k.starts_with("t5:")));
        let names: Vec<&Choice> = plain.iter().filter_map(|k| choices.iter().find(|c| &c.key == k)).collect();
        assert!(names.iter().all(|c| c.game == Some("BO1")));
        let with = built_ladder(game, true, &choices, 60, None);
        assert!(with.len() > plain.len());
    }

    #[test]
    fn a_short_pool_gives_a_shorter_ladder() {
        let ladder = built_ladder(GunOrder::Snipers, false, &pool(), 40, None);
        // Six MW2 and six BO1 snipers in the pool.
        assert_eq!(ladder.len(), 12);
    }

    #[test]
    fn the_same_gun_from_two_games_comes_once_and_upgrades_never() {
        let choices = vec![
            gun("t4:ray_gun_zm", "Pistols", "WaW Zombies", 0),
            gun("t5:ray_gun_zm", "Pistols", "BO1 Zombies", 1),
            gun("t4:ray_gun_upgraded_zm", "Pistols", "WaW Zombies", 2),
            gun("t5:knife_ballistic", "Pistols", "BO1", 3),
            gun("t5:m1911", "Pistols", "BO1", 4),
        ];
        let mut choices = choices;
        choices[1].name = choices[0].name.clone();
        let ladder = built_ladder(GunOrder::Pistols, true, &choices, 10, None);
        assert_eq!(ladder, ["t5:m1911", "t5:ray_gun_zm"]);
    }

    #[test]
    fn spread_keeps_the_first_and_last() {
        let all: Vec<usize> = (0..18).collect();
        let five = spread(&all, 5);
        assert_eq!(five.len(), 5);
        assert_eq!((five[0], five[4]), (0, 17));
    }
}
