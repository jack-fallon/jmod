//! `outfits` — the shared appearance from the console, and the
//! compatibility report.

use bevy::prelude::*;

use crate::{ConsoleCommand, ConsoleLine};

/// `outfits report` | `outfits list [words]` |
/// `outfits set <allies|axis|ffa|zombies> <words|default>` | `outfits show`.
pub(crate) fn route_outfit_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut line: ResMut<ConsoleLine>,
    mut scratch: ResMut<ui::ClassSetupScratch>,
    identity: Option<Res<frame::LaunchIdentity>>,
) {
    for cmd in events.read() {
        if cmd.name != "outfits" {
            continue;
        }
        let catalog = assets::outfit_catalog::catalog();
        line.0 = match cmd.args.first().map(String::as_str) {
            Some("report") => {
                let root = identity
                    .as_deref()
                    .map(|identity| identity.artifacts.clone())
                    .filter(|dir| !dir.as_os_str().is_empty())
                    .unwrap_or_else(|| std::path::PathBuf::from("Data"));
                match assets::outfit_catalog::write_report(&root.join("profile").join("outfit-report.tsv")) {
                    Ok(summary) => summary,
                    Err(error) => format!("outfits: report not written — {error}"),
                }
            }
            Some("list") => {
                let query = cmd.args[1..].join(" ");
                let hits: Vec<String> = catalog
                    .outfits
                    .iter()
                    .filter(|outfit| outfits::matches(&outfit.naming, &query))
                    .map(|outfit| format!("{} ({} {}, {})", outfit.key, outfit.naming.family, outfit.naming.variant, outfit.faction.label()))
                    .collect();
                format!("outfits: {} match\n{}", hits.len(), hits.iter().take(40).cloned().collect::<Vec<_>>().join("\n"))
            }
            Some("set") => set(&cmd.args[1..], &mut scratch, &catalog),
            Some("preview") => {
                // `outfits preview <words|key> [yaw...]`: numbers at the end are angles.
                let mut words: Vec<&str> = cmd.args[1..].iter().map(String::as_str).collect();
                let mut yaws = Vec::new();
                while let Some(yaw) = words.last().and_then(|w| w.parse::<f32>().ok()) {
                    yaws.insert(0, yaw);
                    words.pop();
                }
                if yaws.is_empty() {
                    yaws.push(0.0);
                }
                let query = words.join(" ");
                let found = catalog
                    .by_key(&query)
                    .or_else(|| catalog.outfits.iter().find(|outfit| outfits::matches(&outfit.naming, &query)));
                match found {
                    None => format!("outfits: nothing matches `{query}`"),
                    Some(outfit) => {
                        let root = identity
                            .as_deref()
                            .map(|identity| identity.artifacts.clone())
                            .filter(|dir| !dir.as_os_str().is_empty())
                            .unwrap_or_else(|| std::path::PathBuf::from("Data"));
                        let key = outfit.key.clone();
                        let stem = outfit.body.clone();
                        let _ = std::thread::Builder::new().name("outfit preview png".into()).spawn(move || {
                            for yaw in yaws {
                                let path = root.join("screenshots").join(format!("preview_{stem}_{yaw:.0}.png"));
                                match assets::outfit_preview::write_png(&key, yaw, &path, std::time::Duration::from_secs(60)) {
                                    Ok(()) => diag::info!(Console, "outfits: preview written {}", path.display()),
                                    Err(error) => diag::warn!(Console, "outfits: preview of {key} failed — {error}"),
                                }
                            }
                        });
                        format!("outfits: rendering {} ({})", outfit.key, outfit.label())
                    }
                }
            }
            Some("show") | None => format!(
                "outfits: allies {}, axis {}, ffa/sandbox {}, zombies {}",
                or_default(&scratch.look[0]),
                or_default(&scratch.look[1]),
                or_default(&scratch.look[2]),
                or_default(&scratch.look[3]),
            ),
            Some(other) => format!("outfits: unknown `{other}` (report | list | set | show | preview)"),
        };
        diag::info!(Console, "{}", line.0);
    }
}

fn or_default(key: &str) -> &str {
    if key.is_empty() { "default" } else { key }
}

fn set(args: &[String], scratch: &mut ui::ClassSetupScratch, catalog: &assets::outfit_catalog::OutfitCatalog) -> String {
    let (Some(side), Some(_)) = (args.first(), args.get(1)) else {
        return "outfits: set <allies|axis|ffa|zombies> <words|default>".into();
    };
    let Some(side_index) = outfits::Side::ALL
        .iter()
        .position(|s| s.label().eq_ignore_ascii_case(side))
    else {
        return format!("outfits: `{side}` is not allies, axis, ffa or zombies");
    };
    let side = outfits::Side::ALL[side_index];
    let query = args[1..].join(" ");
    let key = if query.eq_ignore_ascii_case("default") {
        String::new()
    } else if assets::codol_characters::Look::parse(&query).is_some() {
        // A CoD Online look, `codol:<tf|sc>:<item>,...`.
        query.clone()
    } else if let Some(outfit) = catalog.by_key(&query).filter(|outfit| side.permits(outfit.faction)) {
        outfit.key.clone()
    } else {
        let hits: Vec<&assets::outfit_catalog::Outfit> = catalog
            .outfits
            .iter()
            .filter(|outfit| side.permits(outfit.faction) && outfits::matches(&outfit.naming, &query))
            .collect();
        match hits.as_slice() {
            [] => return format!("outfits: nothing for {} matches `{query}`", side.label()),
            [first, ..] => first.key.clone(),
        }
    };
    scratch.look[side_index] = key.clone();
    format!("outfits: {} → {}", side.label(), or_default(&key))
}
