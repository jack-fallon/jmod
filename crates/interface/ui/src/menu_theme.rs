//! The menu background's look (`GameSettings::menu_theme`, an index into
//! `frame::MENU_THEMES`). Screens build their backgrounds in plain functions
//! without the settings, so the current theme is mirrored here each frame.
//!
//! Each theme follows its game's own menus, drawing the game's real menu art
//! where its files have it (`assets::menu_theme_art`, NX1's zone art), over
//! MW2's animated smoke recoloured to suit:
//! - Modern Warfare 2: MW2's own smoke and warm glow (the default).
//! - Future Warfare: NX1's menu art in blue smoke, cyan highlight.
//! - Modern Warfare 3: MW3's soldier in green-grey fog, green highlight.
//! - Call of Duty 4 / World at War: their smoky battlefield back, a fog band
//!   scrolling across it and the front layer (COD4's helicopter, WaW's
//!   helmets on rifles). WaW's art is turned to greyscale, after its
//!   black-and-white title screen, with a white-grey highlight.
//! - Black Ops: BO1's press-start art in blue-teal haze, white highlight.
//! - Black Ops II: its MP menu's soldiers (`menu_mp_soldiers`, read from
//!   `ui_mp` and its image packages) on the dark LUI backdrop, near-black
//!   smoke, orange glow and selection.
//!
//! The CoD Online edition always draws its own look, not a picked theme:
//! its smoky blue backdrop in teal smoke, with its teal selection.

use std::sync::atomic::{AtomicU8, Ordering};

use bevy::prelude::*;
use bevy::tasks::futures_lite::future;

static THEME: AtomicU8 = AtomicU8::new(0);

/// One picture layer of a theme, in the 640×480 frame.
pub(crate) struct Layer {
    /// `assets::menu_theme_art::THEME_IMAGES` entry, or an NX1 zone image.
    pub game: &'static str,
    pub image: &'static str,
    pub alpha: f32,
    /// Drawn as wide as this and scrolled across by its whole width over the
    /// period (seconds); `None` fills the screen.
    pub scroll: Option<(f32, f32)>,
    /// Keep the image's shape (centred) instead of stretching it to the
    /// screen.
    pub contain: bool,
}

/// What a theme draws.
pub(crate) struct Look {
    /// MW2's smoke base and clouds, multiplied by this RGB and alpha.
    pub smoke: [f32; 4],
    /// MW2's pulsing glow: its colour and strength (0 hides it).
    pub glow: [f32; 4],
    /// Pictures over the smoke base, back to front.
    pub layers: &'static [Layer],
    /// Clouds drawn in front of the pictures, so they still drift.
    pub clouds_over: bool,
    /// The focused row's bar.
    pub selection: [f32; 4],
}

const LOOKS: [Look; 7] = [
    // Modern Warfare 2.
    Look {
        smoke: [1.0, 1.0, 1.0, 1.0],
        glow: [1.0, 1.0, 1.0, 1.0],
        layers: &[],
        clouds_over: false,
        selection: [0.0, 0.0, 0.0, 1.0],
    },
    // Future Warfare.
    Look {
        smoke: [0.55, 0.75, 1.15, 1.0],
        glow: [1.0, 1.0, 1.0, 0.0],
        layers: &[Layer { game: "nx1", image: "nx1_ui/menu_sp_image", alpha: 0.85, scroll: None, contain: false }],
        clouds_over: true,
        // Cyan bar, after its blue-teal scheme.
        selection: [0.1, 0.72, 0.95, 0.55],
    },
    // Modern Warfare 3: the soldier in green-grey fog, light smoke drifting.
    Look {
        smoke: [0.75, 0.88, 0.75, 0.35],
        glow: [0.7, 1.0, 0.6, 0.0],
        layers: &[Layer { game: "iw5", image: "background_image", alpha: 1.0, scroll: None, contain: false }],
        clouds_over: true,
        // MW3's green.
        selection: [0.38, 0.8, 0.22, 0.55],
    },
    // Call of Duty 4.
    Look {
        smoke: [0.8, 0.78, 0.72, 0.0],
        glow: [1.0, 1.0, 1.0, 0.0],
        layers: &[
            Layer { game: "iw3", image: "bg_back", alpha: 1.0, scroll: None, contain: false },
            Layer { game: "iw3", image: "bg_fogscroll", alpha: 0.6, scroll: Some((1280.0, 50.0)), contain: false },
            Layer { game: "iw3", image: "bg_front", alpha: 1.0, scroll: None, contain: false },
        ],
        clouds_over: false,
        selection: [0.0, 0.0, 0.0, 1.0],
    },
    // World at War: grey smoke, fog and the helmets on rifles.
    Look {
        smoke: [0.7, 0.7, 0.7, 0.0],
        glow: [1.0, 1.0, 1.0, 0.0],
        layers: &[
            Layer { game: "t4", image: "bg_back", alpha: 1.0, scroll: None, contain: false },
            Layer { game: "t4", image: "bg_fogscroll", alpha: 0.6, scroll: Some((1280.0, 50.0)), contain: false },
            Layer { game: "t4", image: "bg_front", alpha: 1.0, scroll: None, contain: false },
        ],
        clouds_over: false,
        // White-grey, after its black-and-white title screen.
        selection: [0.85, 0.85, 0.85, 0.4],
    },
    // Black Ops: blue-teal haze, white highlight bar.
    Look {
        smoke: [0.45, 0.7, 0.8, 0.4],
        glow: [1.0, 1.0, 1.0, 0.0],
        layers: &[
            Layer { game: "t5", image: "menu_background_press_start", alpha: 1.0, scroll: None, contain: false },
            Layer { game: "t5", image: "bg_fogscrollthin", alpha: 0.25, scroll: Some((1280.0, 60.0)), contain: false },
        ],
        clouds_over: true,
        selection: [1.0, 1.0, 1.0, 0.32],
    },
    // Black Ops II: its MP menu's soldiers in near-black smoke over the
    // dark LUI backdrop, a thin fog drifting, orange glow and selection.
    Look {
        smoke: [0.3, 0.3, 0.32, 0.45],
        glow: [1.0, 0.45, 0.05, 0.25],
        layers: &[
            Layer { game: "t6", image: "lui_bkg", alpha: 1.0, scroll: None, contain: false },
            Layer { game: "t6", image: "menu_mp_soldiers", alpha: 1.0, scroll: None, contain: false },
            Layer { game: "t6", image: "bg_fogscrollthin", alpha: 0.12, scroll: Some((1280.0, 70.0)), contain: false },
        ],
        clouds_over: true,
        selection: [0.95, 0.42, 0.02, 0.9],
    },
];

/// CoD Online's look: its blue backdrop under teal smoke, and the teal of
/// its selected navigation tab.
const COD_ONLINE: Look = Look {
    smoke: [0.45, 0.72, 0.8, 0.35],
    glow: [0.35, 0.8, 0.9, 0.0],
    layers: &[Layer {
        game: "codol",
        image: assets::menu_theme_art::CODOL_BACKDROP,
        alpha: 1.0,
        scroll: None,
        contain: false,
    }],
    clouds_over: true,
    selection: [0.23, 0.45, 0.49, 0.85],
};

/// The current `frame::MENU_THEMES` index.
pub(crate) fn current() -> u8 {
    THEME.load(Ordering::Relaxed)
}

/// The current theme's look.
pub(crate) fn look() -> &'static Look {
    if diag::edition::is_cod_online() {
        return &COD_ONLINE;
    }
    LOOKS.get(usize::from(current())).unwrap_or(&LOOKS[0])
}

/// True while Future Warfare's own menu art should be loaded and drawn.
pub(crate) fn wants_nx1_art() -> bool {
    current() == frame::MENU_THEME_NX1
}

/// The name a layer's image is drawn by.
pub(crate) fn layer_material(layer: &Layer) -> String {
    if layer.game == "nx1" {
        layer.image.to_owned()
    } else {
        assets::menu_theme_art::material(layer.game, layer.image)
    }
}

/// The focused row's bar colour.
pub(crate) fn selection_fill() -> Color {
    let [r, g, b, a] = look().selection;
    Color::srgba(r, g, b, a)
}

/// True when the focused row's bar is MW2's black one (drawn from its image).
pub(crate) fn selection_is_black() -> bool {
    look().selection[..3] == [0.0; 3]
}

pub(crate) fn sync_menu_theme(settings: Res<frame::GameSettings>) {
    let theme = if usize::from(settings.menu_theme) < frame::MENU_THEMES.len() {
        settings.menu_theme
    } else {
        0
    };
    THEME.store(theme, Ordering::Relaxed);
}

/// Multiplies an RGBA colour by the theme's smoke colour and alpha.
pub(crate) fn tinted(color: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = look().smoke;
    [color[0] * r, color[1] * g, color[2] * b, color[3] * a]
}

/// The camo pictures, loaded after the theme's own art.
const CAMO_ART: &str = "camos";

/// Loading of the theme games' IWD art, one game at a time.
#[derive(Resource, Default)]
pub(crate) struct ThemeArt {
    loaded: Vec<&'static str>,
    task: Option<(&'static str, bevy::tasks::Task<(Vec<assets::ZoneUiImage>, Vec<String>)>)>,
}

/// Loads the current theme's art from its game's IWDs once and adds it to
/// the menu images (the catalog changing rebuilds the menu).
pub(crate) fn sync_theme_art(mut art: ResMut<ThemeArt>, mut catalog: ResMut<assets::MenuCatalog>) {
    if let Some((game, task)) = art.task.as_mut()
        && let Some((images, report)) = future::block_on(future::poll_once(task))
    {
        let game = *game;
        for line in report {
            diag::info!(Ui, "{line}");
        }
        for image in images {
            catalog.zone_images.insert(image.material.clone(), image);
        }
        art.loaded.push(game);
        art.task = None;
    }
    let wanted = look()
        .layers
        .iter()
        .map(|layer| layer.game)
        .find(|game| *game != "nx1" && !art.loaded.contains(game))
        .or_else(|| {
            // jmod's class editor offers every game's camos.
            (!diag::edition::is_cod_online()
                && !diag::edition::is_future_warfare()
                && !art.loaded.contains(&CAMO_ART))
            .then_some(CAMO_ART)
        });
    if let Some(game) = wanted
        && art.task.is_none()
    {
        art.task = Some((game, assets::load_pool().spawn(async move {
            if game == CAMO_ART {
                assets::menu_theme_art::load_camo_art()
            } else {
                assets::menu_theme_art::load(game)
            }
        })));
    }
}
