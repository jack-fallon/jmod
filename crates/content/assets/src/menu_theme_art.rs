//! Menu background art from the other Call of Duty games' IWDs, for jmod's
//! menu themes: COD4's and WaW's smoky battlefield layers, MW3's soldier in
//! the fog and BO1's press-start art. Each image is decoded from its game's
//! `main` folder by name and handed to the menu as a `ZoneUiImage` named
//! `theme_ui/<game>/<image>`.
//!
//! BO2 ships no IWDs: its menu images are read from its `ui_mp` zone and
//! the image packages (ipaks) beside it.
//!
//! CoD Online's menus are Scaleform movies whose pictures are ordinary
//! images in its encrypted IWDs, named by hash: its logo, the play-mode
//! cards and the Spec Ops map view's smoky backdrop, drawn by the CoD Online
//! edition's own main menu, and its player card art by plain names: the
//! calling cards, emblems, rank icons and prestige badges.

use std::sync::Arc;

use asset_game::ZoneUiImage;

/// CoD Online's logo: CALL OF DUTY over its Chinese title and ONLINE.
pub const CODOL_LOGO: &str = "ui_dc1363581191f8a0";
/// Its blue smoky backdrop (the Spec Ops map view's).
pub const CODOL_BACKDROP: &str = "ui_ae7099ee32aa7a0f";
/// Its play-mode cards: Multiplayer, Spec Ops and Zombies.
pub const CODOL_CARD_MP: &str = "ui_a3e467343da141c4";
pub const CODOL_CARD_SPEC_OPS: &str = "ui_f9968c3ea78b9c7f";
pub const CODOL_CARD_ZOMBIES: &str = "ui_02d11e5ce742a28b";

/// CoD Online's calling-card backgrounds (`pcb_*_item_icon`), in its own
/// order: the default first, then each set.
pub const CODOL_CARDS: [&str; 35] = [
    "default", "camo01", "camo02", "camo03", "camo04", "camo05", "camo06", "landscape01", "landscape02",
    "landscape03", "landscape04", "landscape05", "landscape06", "chinese01", "chinese02", "chinese03", "chinese04",
    "chinese05", "chinese06", "cartoon01", "cartoon02", "cartoon03", "cartoon04", "cartoon05", "cartoon06",
    "cartoon07", "amorphous01", "amorphous02", "amorphous03", "amorphous04", "amorphous05", "amorphous06", "alpha1",
    "alpha3", "cb",
];

/// CoD Online's emblems (`pci_*_item_icon`).
pub const CODOL_EMBLEMS: [&str; 27] = [
    "default", "emblems1", "emblems2", "emblems3", "emblems4", "emblems5", "emblems6", "emblems7", "emblems8",
    "emblems9", "emblems10", "emblems11", "emblems12", "emblems13", "emblems14", "emblems15", "emblems16",
    "emblems17", "emblems18", "emblems19", "emblems20", "emblems21", "emblems22", "tf141", "alpha1", "alpha3", "cb",
];

/// CoD Online's rank icons (`cardicon_rank_*`), by MW2's rank names: the
/// same ranks in its own art.
pub const CODOL_RANKS: [&str; 22] = [
    "pvt1", "pfc1", "spc1", "cpl1", "sgt1", "ssgt1", "sgtfc1", "msgt1", "fsgt1", "sgtmaj1", "cmdsgtmaj1", "2ndlt1",
    "1stlt1", "capt1", "maj1", "ltcol1", "col1", "bgen1", "majgen1", "ltgen1", "gen1", "comm",
];

/// A CoD Online calling card's picture, by its place in [`CODOL_CARDS`].
pub fn codol_card(index: u32) -> Option<String> {
    let name = CODOL_CARDS.get(index as usize)?;
    Some(material("codol", &format!("pcb_{name}_item_icon")))
}

/// A CoD Online emblem's picture, by its place in [`CODOL_EMBLEMS`].
pub fn codol_emblem(index: u32) -> Option<String> {
    let name = CODOL_EMBLEMS.get(index as usize)?;
    Some(material("codol", &format!("pci_{name}_item_icon")))
}

/// CoD Online's icon for an MW2 rank icon name (`rank_pvt1`). It has no
/// prestige; the `cardicon_prestige_*` pictures in its files are leftovers.
pub fn codol_rank_icon(mw2_icon: &str) -> Option<String> {
    let rank = mw2_icon.strip_prefix("rank_")?;
    let rank = if rank.starts_with("comm") { "comm" } else { rank };
    CODOL_RANKS
        .contains(&rank)
        .then(|| material("codol", &format!("cardicon_rank_{rank}")))
}

/// Every card, emblem and rank picture CoD Online's player card
/// draws, by IWD image name.
fn codol_card_art() -> Vec<String> {
    let cards = CODOL_CARDS.iter().map(|name| format!("pcb_{name}_item_icon"));
    let emblems = CODOL_EMBLEMS.iter().map(|name| format!("pci_{name}_item_icon"));
    let ranks = CODOL_RANKS.iter().map(|name| format!("cardicon_rank_{name}"));
    // The camo picker's pictures, too.
    let camos = crate::camos_of(asset_core::AssetNamespace::Codol)
        .iter()
        .filter_map(|camo| camo.image.strip_prefix("theme_ui/codol/").map(str::to_owned));
    cards.chain(emblems).chain(ranks).chain(camos).collect()
}

/// The images each game's theme draws, by IWD image name.
pub const THEME_IMAGES: [(&str, &[&str]); 6] = [
    ("iw3", &["bg_back", "bg_fogscroll", "bg_front"]),
    ("t4", &["bg_back", "bg_fogscroll", "bg_front"]),
    ("iw5", &["background_image"]),
    ("t5", &["menu_background_press_start", "bg_fogscrollthin"]),
    ("t6", &["lui_bkg", "menu_mp_soldiers", "bg_fogscrollthin"]),
    (
        "codol",
        &[CODOL_BACKDROP, CODOL_LOGO, CODOL_CARD_MP, CODOL_CARD_SPEC_OPS, CODOL_CARD_ZOMBIES],
    ),
];

/// Games whose theme art is drawn in greyscale: WaW's title screen is
/// black and white.
const GREYSCALE: [&str; 1] = ["t4"];

fn greyscale(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let luma = (0.299 * f32::from(pixel[0]) + 0.587 * f32::from(pixel[1]) + 0.114 * f32::from(pixel[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
        pixel[..3].fill(luma);
    }
}

/// Front layers whose last rows hold packing debris (a ragged dark strip
/// with a stray opaque sliver): faded out at the bottom.
const FADE_BOTTOM: [(&str, &str); 1] = [("t4", "bg_front")];

/// Square art cover-fitted to a 16:9 screen: cropped to 16:9 here (its top
/// at this fraction of the height) and drawn full screen, so it is never
/// stretched on a widescreen window.
const CROP_WIDE: [(&str, &str, f32); 1] = [("t6", "menu_mp_soldiers", 0.12)];

/// Crops an image to 16:9, starting `top` of the way down.
fn crop_wide(rgba: Vec<u8>, width: u32, height: u32, top: f32) -> (u32, Vec<u8>) {
    let rows = (width as usize * 9 / 16).min(height as usize);
    let first = (height as f32 * top.clamp(0.0, 1.0)) as usize;
    let first = first.min(height as usize - rows);
    let stride = width as usize * 4;
    (rows as u32, rgba[first * stride..(first + rows) * stride].to_vec())
}

/// Fades alpha to nothing over the bottom eighth of the image.
fn fade_bottom(rgba: &mut [u8], width: u32, height: u32) {
    let (width, height) = (width as usize, height as usize);
    let start = height - height / 8;
    for y in start..height {
        let keep = 1.0 - (y - start) as f32 / (height - start) as f32;
        let keep = keep * keep;
        for pixel in rgba[y * width * 4..(y + 1) * width * 4].chunks_exact_mut(4) {
            pixel[3] = (f32::from(pixel[3]) * keep) as u8;
        }
    }
}

/// The name a theme image is drawn by.
pub fn material(prefix: &str, image: &str) -> String {
    format!("theme_ui/{prefix}/{image}")
}

/// Zones each game's `main` folder is found from; the first one present wins.
const ANCHOR_ZONES: [&str; 3] = ["code_post_gfx_mp", "ui_mp", "common_mp"];

/// The zones BO2 keeps its camo pictures in: the packs' with the menus, the
/// game's own with the start-up images.
const T6_CAMO_ZONES: [&str; 3] = ["code_post_gfx_mp", "patch_ui_mp", "patch_mp"];

/// The camo picker's pictures of every installed game. BO2's come from its
/// zones; the others' from IWDs.
pub fn load_camo_art() -> (Vec<ZoneUiImage>, Vec<String>) {
    use asset_core::AssetNamespace as N;
    let mut images = Vec::new();
    let mut report = Vec::new();
    let root = match asset_transport::games_root_from_env() {
        Ok(root) => root,
        Err(error) => return (images, vec![format!("camo art: {error}")]),
    };
    for namespace in [N::Iw3, N::Iw5, N::T5, N::T6, N::Codol] {
        let prefix = namespace.as_str();
        let names: Vec<&str> = crate::camos_of(namespace)
            .iter()
            .filter_map(|camo| camo.image.strip_prefix("theme_ui/")?.strip_prefix(prefix)?.strip_prefix('/'))
            .collect();
        if names.is_empty() {
            continue;
        }
        if namespace == N::T6 {
            let (more, lines) = load_t6(&root, &T6_CAMO_ZONES, &names);
            images.extend(more);
            report.extend(lines);
            continue;
        }
        let main = ANCHOR_ZONES.iter().find_map(|zone| {
            let found = asset_transport::find_zone_file(&root, &format!("{prefix}:{zone}")).ok()?;
            asset_material::game_main_for_zone(&found.path).ok()
        });
        let Some(main) = main else {
            report.push(format!("camo art: {prefix} is not installed"));
            continue;
        };
        let mut found = 0;
        for name in &names {
            let Ok(Some((width, height, rgba))) = asset_material::decode_ui_image_from_main(&main, name) else {
                continue;
            };
            found += 1;
            let material = material(prefix, name);
            images.push(ZoneUiImage {
                material: material.clone(),
                image: material,
                width,
                height,
                rgba: Arc::new(rgba),
                source: "camo",
            });
        }
        report.push(format!("camo art: {prefix} {found} of {}", names.len()));
    }
    (images, report)
}

/// Decodes one game's theme images. Returns the images found and a report
/// line per image or failure.
pub fn load(prefix: &str) -> (Vec<ZoneUiImage>, Vec<String>) {
    let mut images = Vec::new();
    let mut report = Vec::new();
    let Some((_, names)) = THEME_IMAGES.iter().find(|(game, _)| *game == prefix) else {
        return (images, vec![format!("menu theme art: no images listed for {prefix}")]);
    };
    let root = match asset_transport::games_root_from_env() {
        Ok(root) => root,
        Err(error) => return (images, vec![format!("menu theme art: {error}")]),
    };
    if prefix == "t6" {
        return load_t6(&root, &T6_UI_ZONES, names);
    }
    let main = ANCHOR_ZONES.iter().find_map(|zone| {
        let found = asset_transport::find_zone_file(&root, &format!("{prefix}:{zone}")).ok()?;
        asset_material::game_main_for_zone(&found.path).ok()
    });
    let Some(main) = main else {
        return (images, vec![format!("menu theme art: {prefix}: no main folder found")]);
    };
    // CoD Online's player card art comes with its theme.
    let card_art = if prefix == "codol" { codol_card_art() } else { Vec::new() };
    for name in names.iter().copied().chain(card_art.iter().map(String::as_str)) {
        match asset_material::decode_ui_image_from_main(&main, name) {
            Ok(Some((width, height, mut rgba))) => {
                if GREYSCALE.contains(&prefix) {
                    greyscale(&mut rgba);
                }
                if FADE_BOTTOM.contains(&(prefix, name)) {
                    fade_bottom(&mut rgba, width, height);
                }
                report.push(format!("menu theme art: {prefix} {name} {width}x{height}"));
                let material = material(prefix, name);
                images.push(ZoneUiImage {
                    material: material.clone(),
                    image: material,
                    width,
                    height,
                    rgba: Arc::new(rgba),
                    source: "menu theme",
                });
            }
            Ok(None) => report.push(format!("menu theme art: {prefix} {name} is in no IWD")),
            Err(error) => report.push(format!("menu theme art: {prefix} {name}: {error}")),
        }
    }
    (images, report)
}

/// BO2's zones with its MP menu images (`menu_mp_*`, `lui_*`); the patch
/// zone has the soldiers at 2048. BO2 has no IWDs: the images are read from
/// the zones and, when streamed, from the image packages beside them.
const T6_UI_ZONES: [&str; 2] = ["ui_mp", "patch_ui_mp"];

fn load_t6(
    root: &asset_transport::GamesRoot,
    zones: &[&str],
    names: &[&str],
) -> (Vec<ZoneUiImage>, Vec<String>) {
    let mut images = Vec::new();
    let mut report = Vec::new();
    for zone in zones {
        let Ok(found) = asset_transport::find_zone_file(root, &format!("t6:{zone}")) else {
            report.push(format!("menu theme art: t6 {zone}: no zone"));
            continue;
        };
        let wanted = |name: &str| names.contains(&name);
        match crate::lane::t6::capture_ui_images(&found.path, &wanted) {
            Ok((_, decoded, notes)) => {
                report.extend(notes.into_iter().map(|n| format!("menu theme art: t6 {zone}: {n}")));
                for (name, width, height, rgba) in decoded {
                    // A zone can hold an image at two sizes: keep the larger.
                    if images.iter().any(|i: &ZoneUiImage| i.material == material("t6", &name) && i.width >= width) {
                        continue;
                    }
                    images.retain(|i| i.material != material("t6", &name));
                    report.push(format!("menu theme art: t6 {name} {width}x{height}"));
                    let (height, rgba) = match CROP_WIDE.iter().find(|(g, n, _)| *g == "t6" && *n == name) {
                        Some((_, _, top)) => crop_wide(rgba, width, height, *top),
                        None => (height, rgba),
                    };
                    let material = material("t6", &name);
                    images.push(ZoneUiImage {
                        material: material.clone(),
                        image: material,
                        width,
                        height,
                        rgba: Arc::new(rgba),
                        source: "menu theme",
                    });
                }
            }
            Err(error) => report.push(format!("menu theme art: t6 {zone}: {error}")),
        }
    }
    (images, report)
}
