#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmVision {
    pub enable: bool,
    pub contrast: f32,
    pub brightness: f32,
    pub desaturation: f32,
    pub desaturation_dark: f32,
    pub invert: bool,
    pub light_tint: [f32; 3],
    pub medium_tint: [f32; 3],
    pub dark_tint: [f32; 3],
    pub glow_enable: bool,
    pub glow_radius: f32,
    pub glow_bloom_cutoff: f32,
    pub glow_bloom_desaturation: f32,
    pub glow_bloom_intensity: f32,
}

impl Default for FilmVision {
    fn default() -> Self {
        Self {
            enable: false,
            contrast: 1.0,
            brightness: 0.0,
            desaturation: 0.0,
            desaturation_dark: 0.0,
            invert: false,
            light_tint: [1.0; 3],
            medium_tint: [1.0; 3],
            dark_tint: [1.0; 3],
            glow_enable: false,
            glow_radius: 0.0,
            glow_bloom_cutoff: 0.0,
            glow_bloom_desaturation: 0.0,
            glow_bloom_intensity: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilmVisionParseError {
    Decode,
    InvalidScalar(&'static str),
    InvalidVector(&'static str),
    MissingField(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct T6FilmGrade(pub [[f32; 4]; T6_FILM_ROWS]);

/// Fourteen rows of colour grade, then nine of bloom.
pub const T6_FILM_ROWS: usize = 23;

pub fn parse_t6_film_grade(text: &str) -> Option<T6FilmGrade> {
    let mut rows = [None; T6_FILM_ROWS];
    // The Zombies maps' never say so, and are on.
    let mut enabled = true;
    let keys = [
        "vc_RS", "vc_RE", "vc_SMR", "vc_SMG", "vc_SMB", "vc_MMR", "vc_MMG", "vc_MMB", "vc_HMR",
        "vc_HMG", "vc_HMB", "vc_FGM", "vc_FSM", "vc_FBM", "vc_RGBH", "vc_RGBL", "vc_YH",
        "vc_YL", "vc_LIB", "vc_LIW", "vc_LIG", "vc_LOB", "vc_LOW",
    ];
    for line in text.lines().map(str::trim) {
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key == "r_filmEnable" {
            enabled = value.parse::<f32>().is_ok_and(|v| v.is_finite() && v > 0.0);
        } else if let Some(index) = keys.iter().position(|&candidate| candidate == key) {
            let mut values = value.split_whitespace();
            let mut row = [0.0; 4];
            for component in &mut row {
                *component = values
                    .next()?
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())?;
            }
            if values.next().is_some() {
                return None;
            }
            rows[index] = Some(row);
        }
    }
    if !enabled {
        return None;
    }
    let mut grade = [[0.0; 4]; T6_FILM_ROWS];
    for (destination, source) in grade.iter_mut().zip(rows) {
        *destination = source?;
    }
    Some(T6FilmGrade(grade))
}

fn is_vision_source(name: &str) -> bool {
    let name = name.replace('\\', "/").to_ascii_lowercase();
    name.starts_with("vision/") && name.ends_with(".vision")
}

fn scalar(value: &str, key: &'static str) -> Result<f32, FilmVisionParseError> {
    value
        .trim()
        .trim_matches('"')
        .parse()
        .map_err(|_| FilmVisionParseError::InvalidScalar(key))
}

fn vector(value: &str, key: &'static str) -> Result<[f32; 3], FilmVisionParseError> {
    let value = value.trim().trim_matches('"');
    let mut values = value.split_whitespace();
    let x = values
        .next()
        .ok_or(FilmVisionParseError::InvalidVector(key))?
        .parse()
        .map_err(|_| FilmVisionParseError::InvalidVector(key))?;
    let y = values
        .next()
        .ok_or(FilmVisionParseError::InvalidVector(key))?
        .parse()
        .map_err(|_| FilmVisionParseError::InvalidVector(key))?;
    let z = values
        .next()
        .ok_or(FilmVisionParseError::InvalidVector(key))?
        .parse()
        .map_err(|_| FilmVisionParseError::InvalidVector(key))?;
    if values.next().is_some() {
        return Err(FilmVisionParseError::InvalidVector(key));
    }
    Ok([x, y, z])
}

/// CoD Online's files name most settings by number. Worked out from the order the settings are
/// declared in and from which values make sense there, not from a table in the game.
fn numbered_setting(key: &str) -> Option<&'static str> {
    Some(match key {
        "511" => "r_glow",
        "512" => "r_glowbloomcutoff",
        "513" => "r_glowbloomdesaturation",
        "514" => "r_glowbloomintensity0",
        "516" => "r_glowradius0",
        "520" => "r_filmenable",
        "521" => "r_filmbrightness",
        "522" => "r_filmcontrast",
        "523" => "r_filmdesaturation",
        "524" => "r_filmdesaturationdark",
        "525" => "r_filminvert",
        "526" => "r_filmlighttint",
        "527" => "r_filmmediumtint",
        "528" => "r_filmdarktint",
        _ => return None,
    })
}

pub fn parse_film_vision_rawfile(
    name: &str,
    data: &[u8],
    zlib_compressed: bool,
) -> Result<Option<FilmVision>, FilmVisionParseError> {
    if !is_vision_source(name) {
        return Ok(None);
    }
    let source =
        super::decode_rawfile_text(data, zlib_compressed).ok_or(FilmVisionParseError::Decode)?;
    let mut enable = None;
    let mut contrast = None;
    let mut brightness = None;
    let mut desaturation = None;
    let mut desaturation_dark = None;
    let mut invert = None;
    let mut light_tint = None;
    let mut medium_tint = None;
    let mut dark_tint = None;
    let mut glow_enable = None;
    let mut glow_radius = None;
    let mut glow_bloom_cutoff = None;
    let mut glow_bloom_desaturation = None;
    let mut glow_bloom_intensity = None;
    for line in source.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let Some(split) = line.find(char::is_whitespace) else {
            continue;
        };
        let value = line[split..].trim();
        let key = line[..split].to_ascii_lowercase();
        match numbered_setting(&key).unwrap_or(&key) {
            "r_filmenable" => enable = Some(scalar(value, "r_filmEnable")? != 0.0),
            "r_filmcontrast" => contrast = Some(scalar(value, "r_filmContrast")?),
            "r_filmbrightness" => brightness = Some(scalar(value, "r_filmBrightness")?),
            "r_filmdesaturation" => desaturation = Some(scalar(value, "r_filmDesaturation")?),
            "r_filmdesaturationdark" => {
                desaturation_dark = Some(scalar(value, "r_filmDesaturationDark")?)
            }
            "r_filminvert" => invert = Some(scalar(value, "r_filmInvert")? != 0.0),
            "r_filmlighttint" => light_tint = Some(vector(value, "r_filmLightTint")?),
            "r_filmmediumtint" => medium_tint = Some(vector(value, "r_filmMediumTint")?),
            "r_filmdarktint" => dark_tint = Some(vector(value, "r_filmDarkTint")?),
            "r_glow" => glow_enable = Some(scalar(value, "r_glow")? != 0.0),
            "r_glowradius0" => glow_radius = Some(scalar(value, "r_glowRadius0")?),
            "r_glowbloomcutoff" => glow_bloom_cutoff = Some(scalar(value, "r_glowBloomCutoff")?),
            "r_glowbloomdesaturation" => {
                glow_bloom_desaturation = Some(scalar(value, "r_glowBloomDesaturation")?)
            }
            "r_glowbloomintensity0" => {
                glow_bloom_intensity = Some(scalar(value, "r_glowBloomIntensity0")?)
            }
            _ => {}
        }
    }
    let missing = |key| FilmVisionParseError::MissingField(key);

    let glow = match (
        glow_enable,
        glow_radius,
        glow_bloom_cutoff,
        glow_bloom_desaturation,
        glow_bloom_intensity,
    ) {
        (Some(enable), Some(radius), Some(cutoff), Some(desaturation), Some(intensity)) => {
            (enable, radius, cutoff, desaturation, intensity)
        }
        _ => (false, 0.0, 0.0, 0.0, 0.0),
    };
    let desaturation = desaturation.ok_or_else(|| missing("r_filmDesaturation"))?;
    let light_tint = light_tint.ok_or_else(|| missing("r_filmLightTint"))?;
    let dark_tint = dark_tint.ok_or_else(|| missing("r_filmDarkTint"))?;
    Ok(Some(FilmVision {
        enable: enable.ok_or_else(|| missing("r_filmEnable"))?,
        contrast: contrast.ok_or_else(|| missing("r_filmContrast"))?,
        brightness: brightness.ok_or_else(|| missing("r_filmBrightness"))?,
        desaturation,
        desaturation_dark: desaturation_dark.unwrap_or(desaturation),
        invert: invert.ok_or_else(|| missing("r_filmInvert"))?,
        light_tint,
        medium_tint: medium_tint
            .unwrap_or_else(|| std::array::from_fn(|i| (light_tint[i] + dark_tint[i]) * 0.5)),
        dark_tint,
        glow_enable: glow.0,
        glow_radius: glow.1,
        glow_bloom_cutoff: glow.2,
        glow_bloom_desaturation: glow.3,
        glow_bloom_intensity: glow.4,
    }))
}

#[cfg(test)]
mod numbered_tests {
    use super::*;

    #[test]
    fn a_numbered_file_reads_like_a_named_one() {
        let numbered = "511 \"0\"\n516 \"7\"\n512 \"0.75\"\n513 \"0\"\n514 \"0.2\"\n520 \"1\"\n\
            522 \"1.1\"\n521 \"0.05\"\n523 \"0.25\"\n524 \"0.125\"\n525 \"0\"\n\
            526 \"1.1 1.05 1.0\"\n527 \"1 1 1\"\n528 \"0.74 0.77 0.81\"\n2925 \"1\"\n";
        let vision = parse_film_vision_rawfile("vision/mp_x.vision", numbered.as_bytes(), false)
            .unwrap()
            .unwrap();
        assert!(vision.enable && !vision.glow_enable && !vision.invert);
        assert_eq!((vision.contrast, vision.brightness), (1.1, 0.05));
        assert_eq!((vision.desaturation, vision.desaturation_dark), (0.25, 0.125));
        assert_eq!(vision.light_tint, [1.1, 1.05, 1.0]);
        assert_eq!(vision.dark_tint, [0.74, 0.77, 0.81]);
        assert_eq!((vision.glow_radius, vision.glow_bloom_cutoff), (7.0, 0.75));
    }
}
