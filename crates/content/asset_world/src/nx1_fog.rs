use crate::createart::strip_gsc_comments;
use crate::{ExpFog, decode_rawfile_text, parse_set_exp_fog};

pub fn parse_nx1_createart_rawfile(data: &[u8], compressed: bool) -> Option<ExpFog> {
    let text = decode_rawfile_text(data, compressed)?;
    let text = strip_gsc_comments(&text);
    if let Some(fog) = parse_set_exp_fog(&text) {
        return Some(fog);
    }
    let lower = text.to_ascii_lowercase();
    let call = lower.find("setexpfog")?;
    let rest = &text[call + "setexpfog".len()..];
    let open = rest.find('(')?;
    let close = rest[open + 1..].find(')')? + open + 1;
    let args: Vec<_> = rest[open + 1..close].split(',').map(str::trim).collect();
    if args.len() != 15 {
        return None;
    }
    let values: Vec<f32> = args.iter().map(|arg| arg.parse().ok())
        .collect::<Option<_>>()?;
    if values.iter().any(|value| !value.is_finite())
        || values[7..9] != [0.0, 0.0]
        || values[9..].iter().any(|&value| value != 1.0)
    {
        return None;
    }
    parse_set_exp_fog(&format!("setExpFog({})", args[..7].join(",")))
}

/// A campaign `maps/createart/<level>_fog.gsc`: the fog of
/// `create_vision_set_fog( "<level>" )`, set as `ent.<field> = <value>;`.
/// `Some(None)` when the script creates no fog or sets no fields.
/// Sun fog is not read; a script that enables it is refused.
pub fn parse_nx1_vision_set_fog(data: &[u8], compressed: bool) -> Option<Option<ExpFog>> {
    let text = decode_rawfile_text(data, compressed)?;
    let text = strip_gsc_comments(&text);
    // An empty `main() {}` (Rocket) authors no fog either.
    let Some(at) = text.to_ascii_lowercase().find("create_vision_set_fog") else {
        return Some(None);
    };
    let body = &text[at..];
    let field = |name: &str| -> Option<f32> {
        let at = body.find(&format!("ent.{name}"))?;
        let rest = &body[at + name.len() + 4..];
        let value = rest[rest.find('=')? + 1..].split(';').next()?.trim();
        value.parse().ok().filter(|v: &f32| v.is_finite())
    };
    if !body.contains("ent.") {
        return Some(None);
    }
    if field("sunFogEnabled").unwrap_or(0.0) != 0.0 {
        return None;
    }
    Some(Some(ExpFog {
        start_dist: field("startDist")?,
        halfway_dist: field("halfwayDist")?,
        color_rgb: [field("red")?, field("green")?, field("blue")?],
        max_opacity: field("maxOpacity")?,
        transition_time: field("transitionTime").unwrap_or(0.0),
        sun: None,
        volumetric: None,
    }))
}
