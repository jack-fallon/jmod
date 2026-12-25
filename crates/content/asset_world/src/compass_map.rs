use asset_material::MaterialCatalog;

#[derive(Clone, Debug, PartialEq)]
pub struct MapCompassImage {
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapCompassDeclaration {
    pub material: Option<String>,

    pub image: Option<String>,

    pub max_range: Option<f32>,

    pub script: Option<String>,

    pub decoded: Option<MapCompassImage>,
}

#[derive(Clone, Debug, Default)]
pub struct MapCompassSource {
    decl: MapCompassDeclaration,
}

impl MapCompassSource {
    pub fn capture(&mut self, name: &str, data: &[u8], zlib_compressed: bool) {
        if self.decl.material.is_some() || !name.ends_with(".gsc") {
            return;
        }
        let Some(text) = crate::decode_rawfile_text(data, zlib_compressed) else {
            return;
        };
        let Some(material) = setup_minimap_material(&text) else {
            return;
        };
        self.decl.material = Some(material.to_owned());
        self.decl.max_range = compass_max_range(&text);
        self.decl.script = Some(name.to_owned());
    }

    /// MW3 ships its map scripts compiled: the `setupMiniMap` argument is a
    /// NUL-terminated literal in the script's (inflated) string stack.
    pub fn capture_compiled(&mut self, name: &str, stack: &[u8]) {
        if self.decl.material.is_some() || !is_map_main_script(name) {
            return;
        }
        let mut wager = None;
        for literal in stack.split(|&b| b == 0) {
            let Ok(text) = core::str::from_utf8(literal) else {
                continue;
            };
            let Some(at) = text.find("compass_map_") else {
                continue;
            };
            let material = &text[at..];
            if material.to_ascii_lowercase().ends_with("_wager") {
                wager.get_or_insert(material);
                continue;
            }
            self.decl.material = Some(material.to_owned());
            break;
        }
        if self.decl.material.is_none() {
            self.decl.material = wager.map(str::to_owned);
        }
        if self.decl.material.is_some() {
            self.decl.script = Some(name.to_owned());
        }
    }

    /// CoD Online's maps name no picture in a script jmod can read, but each
    /// carries its own under the map's name.
    pub fn use_own_picture(&mut self, zone: &str, materials: &MaterialCatalog) {
        if self.decl.material.is_some() {
            return;
        }
        let carried = |name: &str| {
            materials.images.iter().any(|image| image.name.as_str() == name)
                || materials.materials.iter().any(|material| material.name == name)
        };
        let renamed = CODOL_RENAMED.iter().find(|(map, _)| *map == zone);
        let name = own_minimap(zone, carried).or_else(|| renamed.map(|(_, name)| (*name).to_owned()));
        if let Some(name) = name {
            self.decl.material = Some(name);
            self.decl.script = Some("the map itself".to_owned());
        }
    }

    pub fn resolve(mut self, materials: &MaterialCatalog) -> MapCompassDeclaration {
        if let Some(name) = self.decl.material.as_deref() {
            self.decl.image = materials
                .materials
                .iter()
                .find(|m| m.name == name)
                .and_then(|m| materials.hud_image_name(m))
                .map(str::to_owned)
                // BO1's DLC maps (mp_drivein, mp_outskirts' `compass_map_mp_stockpile`)
                // name a compass material no zone carries; their image has the
                // material's name and sits in a DLC IWD (iw_25.iwd).
                .or_else(|| name.starts_with("compass_map_").then(|| name.to_owned()));
        }
        if self.decl.decoded.is_none()
            && let Some(image_name) = self.decl.image.as_deref()
        {
            self.decl.decoded = in_zone_pixels(materials, image_name);
        }
        self.decl
    }
}

/// CoD Online maps whose picture is in its image packs under another name.
const CODOL_RENAMED: [(&str, &str); 5] = [
    ("mp_ambush_sh", "compass_map_mp_convoy"),
    ("mp_crash_intro", "compass_map_mp_crash_sp"),
    ("mp_crash_tropical", "compass_map_mp_crash_dlc"),
    ("mp_district", "compass_map_mp_district_hh"),
    ("mp_overgrown", "compass_map_mp_overgrown_dlc"),
];

/// The picture among `names` that belongs to the map `zone`: its own name,
/// else the name without its endings (`mp_dome_sh` uses `mp_dome`'s).
fn own_minimap(zone: &str, names: impl Fn(&str) -> bool) -> Option<String> {
    let mut map = zone;
    loop {
        let name = format!("compass_map_{map}");
        if names(&name) {
            return Some(name);
        }
        map = map.rsplit_once('_')?.0;
    }
}

/// The compass picture when the zone itself carries its pixels. `None` for a
/// streamed image, which the HUD reads from the IWD.
fn in_zone_pixels(materials: &MaterialCatalog, image_name: &str) -> Option<MapCompassImage> {
    let image = materials
        .images
        .iter()
        .find(|image| image.name.as_str() == image_name && !image.payload.is_empty())?;
    let (width, height, rgba) = asset_material::decode_zone_image_rgba(
        u32::from(image.width),
        u32::from(image.height),
        image.format,
        &image.payload,
    )
    .ok()?;
    Some(MapCompassImage {
        width,
        height,
        rgba: std::sync::Arc::new(rgba),
    })
}

impl MapCompassDeclaration {
    /// A streamed compass image the map's own game install doesn't carry,
    /// read from another title's `main/` instead. MW2's IW4x DLC ports of
    /// COD4 maps (`zone/dlc/mp_shipment.ff`, `mp_backlot.ff`, …) stream
    /// `compass_map_mp_<map>` from an IWD that the MW2 install lacks; the
    /// COD4 install's `main/iw_01.iwd` has the same picture under that name.
    /// Returns the `main/` the picture was read from, when it was.
    pub fn fill_from_other_titles(&mut self, zone_ff: &std::path::Path) -> Option<std::path::PathBuf> {
        if self.decoded.is_some() {
            return None;
        }
        let image_name = self.image.as_deref()?;
        let own_main = asset_material::game_main_for_zone(zone_ff).ok()?;
        if matches!(asset_material::decode_ui_image_from_main(&own_main, image_name), Ok(Some(_))) {
            return None;
        }
        let games_root = own_main.parent().and_then(std::path::Path::parent)?;
        // COD4's own install first: these maps are its, and another title
        // can carry a different picture under the same name (BO1's
        // `iw_25.iwd` has its own `compass_map_mp_convoy`).
        let cod4_main = asset_transport::NamespaceTrees::discover(&asset_transport::GamesRoot(
            games_root.to_path_buf(),
        ))
        .main_for(asset_core::AssetNamespace::Iw3)
        .map(std::path::Path::to_path_buf);
        let others = asset_transport::game_mains_by_root(games_root).into_iter().flatten();
        for main in cod4_main.into_iter().chain(others) {
            if main == own_main {
                continue;
            }
            if let Ok(Some((width, height, rgba))) =
                asset_material::decode_ui_image_from_main(&main, image_name)
            {
                self.decoded = Some(MapCompassImage { width, height, rgba: std::sync::Arc::new(rgba) });
                return Some(main);
            }
        }
        None
    }
}

/// `maps/mp/mp_<map>` (with or without `.gsc`), not a `_fx`/`_precache` helper.
fn is_map_main_script(name: &str) -> bool {
    let name = name.replace('\\', "/");
    let Some(file) = name.strip_prefix("maps/mp/") else {
        return false;
    };
    let file = file.strip_suffix(".gsc").unwrap_or(file);
    file.starts_with("mp_")
        && !file.contains('/')
        && !file.ends_with("_fx")
        && !file.ends_with("_precache")
}

/// The minimap material a map script sets up. BO1 scripts pick between a
/// wager-match picture (`compass_map_<map>_wager`) and the normal one, wager
/// first; the normal one is what regular matches show.
pub fn setup_minimap_material(script: &str) -> Option<&str> {
    let lower = script.to_ascii_lowercase();
    let mut first = None;
    for (call, _) in lower.match_indices("setupminimap") {
        // Only a call with a literal argument: `_compass.gsc`'s own
        // `setupMiniMap(material)` definition is followed by other strings.
        let Some(material) = call_literal(script, call + "setupminimap".len()) else {
            continue;
        };
        if !material.to_ascii_lowercase().ends_with("_wager") {
            return Some(material);
        }
        first.get_or_insert(material);
    }
    first
}

pub fn compass_max_range(script: &str) -> Option<f32> {
    let lower = script.to_ascii_lowercase();
    let key = lower.find("compassmaxrange")?;
    let after_key = key + "compassmaxrange".len();

    let close = script[after_key..].find('"')? + after_key + 1;
    quoted_after(script, close)?.trim().parse().ok()
}

/// `( "literal"` right after a call name.
fn call_literal(script: &str, from: usize) -> Option<&str> {
    let rest = script.get(from..)?.trim_start().strip_prefix('(')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let len = rest.find('"')?;
    Some(&rest[..len]).filter(|s| !s.is_empty())
}

fn quoted_after(script: &str, from: usize) -> Option<&str> {
    let rest = script.get(from..)?;
    let open = rest.find('"')? + 1;
    let len = rest[open..].find('"')?;
    Some(&rest[open..open + len]).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::setup_minimap_material;

    #[test]
    fn a_map_with_no_script_uses_its_own_picture() {
        let carried = |name: &str| name == "compass_map_mp_dome" || name == "compass_map_mp_duga";
        let own = |zone| super::own_minimap(zone, carried);
        assert_eq!(own("mp_dome_sh").as_deref(), Some("compass_map_mp_dome"));
        assert_eq!(own("mp_dome").as_deref(), Some("compass_map_mp_dome"));
        assert_eq!(own("mp_boomtown"), None);
    }

    #[test]
    fn regular_minimap_wins_over_wager() {
        let script = r##"
            if ( GetDvarInt( #"xblive_wagermatch" ) == 1 )
                maps\mp\_compass::setupMiniMap("compass_map_mp_cosmodrome_wager");
            else
                maps\mp\_compass::setupMiniMap("compass_map_mp_cosmodrome");
        "##;
        assert_eq!(setup_minimap_material(script), Some("compass_map_mp_cosmodrome"));
    }

    #[test]
    fn compiled_stack_names_the_minimap() {
        let mut source = super::MapCompassSource::default();
        let stack = b"\x10\0\0\0ambient_mp_dome\0compass_map_mp_dome_wager\0compass_map_mp_dome\0allies\0";
        source.capture_compiled("maps/mp/mp_dome_fx", stack);
        assert_eq!(source.decl.material, None);
        source.capture_compiled("maps/mp/mp_dome", stack);
        assert_eq!(source.decl.material.as_deref(), Some("compass_map_mp_dome"));
    }

    #[test]
    fn definition_is_not_a_call() {
        let compass_gsc = r#"setupMiniMap(material)
        {
            requiredMapAspectRatio = getdvarfloat("scr_requiredMapAspectRatio");"#;
        assert_eq!(setup_minimap_material(compass_gsc), None);
    }

    #[test]
    fn single_call_is_kept() {
        let script = r#"maps\mp\_compass::setupMiniMap("compass_map_mp_rust");"#;
        assert_eq!(setup_minimap_material(script), Some("compass_map_mp_rust"));
        let wager_only = r#"setupMiniMap("compass_map_x_wager");"#;
        assert_eq!(setup_minimap_material(wager_only), Some("compass_map_x_wager"));
    }
}
