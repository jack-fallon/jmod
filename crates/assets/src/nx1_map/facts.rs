use asset_world::{ExpFog, FilmVision, MapCompassDeclaration};
use fastfile_nx1::{RawFileGeometry, RawFileSink, StreamResult, ZoneStream};

pub(super) struct MapFacts {
    map_script: String,
    vision_file: String,
    pub createart: String,
    pub compass: MapCompassDeclaration,
    /// The map script's `game["attackers"]` / `game["defenders"]`.
    pub attackers: Option<String>,
    pub defenders: Option<String>,
    pub film: Option<FilmVision>,
    pub fog: Option<ExpFog>,
    pub gaps: Vec<String>,
    pub effect_scripts: std::collections::HashMap<String, String>,
    placement_script: String,
    alias_script: String,
    /// Campaign fog lives in `<level>_fog.gsc`, which `<level>_art.gsc` calls.
    fog_script: Option<String>,
}

impl MapFacts {
    pub fn new(stem: &str) -> Self {
        let scripts = if asset_transport::nx1_maps::is_campaign_stem(stem) {
            "maps"
        } else {
            "maps/mp"
        };
        Self {
            map_script: format!("{scripts}/{stem}.gsc"),
            vision_file: format!("vision/{stem}.vision"),
            createart: format!("maps/createart/{stem}_art.gsc"),
            compass: MapCompassDeclaration::default(),
            attackers: None,
            defenders: None,
            film: None,
            fog: None,
            gaps: Vec::new(),
            effect_scripts: Default::default(),
            placement_script: format!("maps/createfx/{stem}_fx.gsc"),
            alias_script: format!("{scripts}/{stem}_fx.gsc"),
            fog_script: asset_transport::nx1_maps::is_campaign_stem(stem)
                .then(|| format!("maps/createart/{stem}_fog.gsc")),
        }
    }
}

impl RawFileSink for MapFacts {
    fn raw_file(&mut self, stream: &ZoneStream<'_>, g: RawFileGeometry) -> StreamResult<()> {
        let Some(name) = g.name else { return Ok(()); };
        let name = stream.cstr(name)?;
        let fog_script = self.fog_script.as_deref() == Some(name);
        if name != self.map_script && name != self.vision_file && name != self.createart
            && name != self.placement_script && name != self.alias_script && !fog_script {
            return Ok(());
        }
        if g.logical_bytes > 4 * 1024 * 1024 || g.stored_bytes > 4 * 1024 * 1024 {
            self.gaps.push(format!("map facts exceed text budget: {name}"));
            return Ok(());
        }
        let Some(data) = g.data else { return Ok(()); };
        let bytes = stream.slice_at(data, 0, g.stored_bytes)?;
        if name == self.placement_script || name == self.alias_script {
            if let Some(text) = asset_world::decode_rawfile_text(bytes, g.zlib_compressed) {
                self.effect_scripts.insert(name.to_owned(), text);
            }
        } else if name == self.map_script {
            if let Some(text) = asset_world::decode_rawfile_text(bytes, g.zlib_compressed) {
                self.compass.material = asset_world::setup_minimap_material(&text).map(str::to_owned);
                self.compass.max_range = asset_world::compass_max_range(&text);
                self.compass.script = Some(name.to_owned());
                self.attackers =
                    asset_audio::game_string_assignment(&text, "attackers").map(str::to_owned);
                self.defenders =
                    asset_audio::game_string_assignment(&text, "defenders").map(str::to_owned);
            }
        } else if fog_script {
            match asset_world::parse_nx1_vision_set_fog(bytes, g.zlib_compressed) {
                Some(fog) => self.fog = fog,
                None => self.gaps.push(format!("unsupported campaign fog: {name}")),
            }
        } else if name == self.createart {
            if self.fog_script.is_none() {
                self.fog = asset_world::parse_nx1_createart_rawfile(bytes, g.zlib_compressed);
                if self.fog.is_none() {
                    self.gaps.push(format!("unsupported map fog: {name}"));
                }
            }
        } else {
            match asset_world::parse_film_vision_rawfile(name, bytes, g.zlib_compressed) {
                Ok(film) => self.film = film,
                Err(error) => self.gaps.push(format!("map film unavailable: {error:?}")),
            }
        }
        Ok(())
    }
}
