use std::collections::{HashMap, HashSet};

use asset_core::{AssetEdge, AssetNamespace, ZoneOwner};
use asset_game::{AuthoredRef, FxDefinitions, OwnedFxEffectDef, OwnedFxElemDef, OwnedFxVisual};
use fastfile_nx1::{FxEffectGeometry, Ptr, ZonePtr, ZoneStream};

#[derive(Default)]
pub(super) struct Effects {
    definitions: Vec<Definition>,
    bytes: usize,
    pub gaps: Vec<String>,
}

struct Definition {
    name: String,
    view: fx_iw4::FxEffectDefView,
    elements: Vec<(usize, OwnedFxElemDef, Vec<Visual>)>,
}

enum Visual {
    Material(Ptr),
    Runner(Option<String>),
    Sound(Option<String>),
    None,
}

fn name(s: &ZoneStream<'_>, p: Ptr) -> Result<Option<String>, String> {
    match s.ptr_at(p, 0).map_err(|e| format!("FX string: {e:?}"))? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(p) => s
            .cstr(s.resolve_alias(p))
            .map(|n| Some(n.to_owned()))
            .map_err(|e| format!("FX string: {e:?}")),
        _ => Err("FX string reference unresolved".into()),
    }
}

fn floats(s: &ZoneStream<'_>, p: Ptr, count: usize) -> Result<Vec<u8>, String> {
    let bytes = s
        .slice_at(p, 0, count.checked_mul(4).ok_or("FX table overflow")?)
        .map_err(|e| format!("FX float span: {e:?}"))?;
    let mut out = Vec::with_capacity(bytes.len());
    for word in bytes.chunks_exact(4) {
        let value = f32::from_be_bytes(word.try_into().unwrap());
        if !value.is_finite() {
            return Err("FX float not finite".into());
        }
        out.extend_from_slice(&value.to_le_bytes());
    }
    Ok(out)
}

fn table(s: &ZoneStream<'_>, p: Ptr, field: usize) -> Result<Option<Ptr>, String> {
    match s
        .ptr_at(p, field)
        .map_err(|e| format!("FX pointer: {e:?}"))?
    {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(p) => Ok(Some(s.resolve_alias(p))),
        _ => Err("FX array reference unresolved".into()),
    }
}

fn element(s: &ZoneStream<'_>, p: Ptr) -> Result<(OwnedFxElemDef, Vec<Visual>), String> {
    let b = s
        .slice_at(p, 0, 348)
        .map_err(|e| format!("FX element: {e:?}"))?;
    let kind = match b[184] {
        0..=2 => b[184],
        6..=7 | 10..=12 | 14 => b[184] - 2,
        kind => return Err(format!("unsupported particle kind {kind}")),
    };
    if s.i32_at(p, 180).map_err(|e| format!("FX seed: {e:?}"))? != 0
        || b[259] != 0
        || s.i32_at(p, 260).map_err(|e| format!("FX seed: {e:?}"))? != 0
    {
        return Err("unsupported particle seed/fade contract".into());
    }
    if table(s, p, 252)?.is_some() {
        return Err("unsupported particle extension".into());
    }
    let mut raw = vec![0; fx_iw4::FX_ELEM_DEF_STRIDE];
    for at in (0..168).step_by(4) {
        let word: [u8; 4] = b[at..at + 4].try_into().unwrap();
        raw[at..at + 4].copy_from_slice(&u32::from_be_bytes(word).to_le_bytes());
        if !matches!(at, 0 | 4 | 8 | 40 | 44 | 48 | 52) && !f32::from_be_bytes(word).is_finite() {
            return Err("FX range not finite".into());
        }
    }
    let fps = s.f32_at(p, 168).map_err(|e| format!("FX atlas: {e:?}"))?;
    let entries = s.i16_at(p, 172).map_err(|e| format!("FX atlas: {e:?}"))?;
    if entries < 0 || entries > 0 && !(entries as u16).is_power_of_two() || b[177] > 8 || b[178] > 8
    {
        return Err("FX atlas dimensions invalid".into());
    }
    if !fps.is_finite() || fps < 0.0 || entries > 1 && (fps > 255.0 || fps.fract() != 0.0) {
        return Err("FX atlas rate not representable".into());
    }
    raw[168..176].copy_from_slice(&[
        b[174],
        b[175],
        if entries > 1 { fps as u8 } else { 0 },
        b[176],
        b[177],
        b[178],
        entries as u8,
        (entries >> 8) as u8,
    ]);
    raw[176..180].copy_from_slice(&[kind, b[185], b[186], b[187]]);
    for a in 0..3 {
        let mid = s
            .f32_at(p, 200 + a * 4)
            .map_err(|e| format!("FX bounds: {e:?}"))?;
        let half = s
            .f32_at(p, 212 + a * 4)
            .map_err(|e| format!("FX bounds: {e:?}"))?;
        if !mid.is_finite() || !half.is_finite() || half < 0.0 {
            return Err("FX bounds invalid".into());
        }
        raw[192 + a * 4..196 + a * 4].copy_from_slice(&(mid - half).to_le_bytes());
        raw[204 + a * 4..208 + a * 4].copy_from_slice(&(mid + half).to_le_bytes());
    }
    raw[228..244].copy_from_slice(&floats(s, p.at(236), 4)?);
    raw[248..251].copy_from_slice(&b[256..259]);
    let view = fx_iw4::fx_elem_def_view(&raw).ok_or("FX native view invalid")?;
    let vel_count = usize::from(view.vel_interval_count) + 1;
    let vis_count = usize::from(view.vis_state_interval_count) + 1;
    let vel_samples = match table(s, p, 188)? {
        Some(v) => floats(s, v, vel_count * 24)?,
        None if view.flags & 0x0300_0000 == 0 => Vec::new(),
        None => return Err("FX velocity samples missing".into()),
    };
    let mut vis_samples = Vec::new();
    if let Some(v) = table(s, p, 192)? {
        for i in 0..vis_count * 2 {
            let state = v.at(i * 24);
            let color = s
                .u32_at(state, 0)
                .map_err(|e| format!("FX colour: {e:?}"))?;
            vis_samples.extend_from_slice(&color.to_le_bytes());
            vis_samples.extend_from_slice(&floats(s, state.at(4), 5)?);
        }
    } else if !matches!(kind, 10 | 12) {
        return Err("FX visual samples missing".into());
    }
    let graph = |offset| {
        vel_samples
            .chunks_exact(96)
            .map(|bytes| {
                let f =
                    |o| f32::from_le_bytes(bytes[offset + o..offset + o + 4].try_into().unwrap());
                fx_iw4::FxElemVec3Range {
                    base: core::array::from_fn(|a| f(a * 4)),
                    amplitude: core::array::from_fn(|a| f(12 + a * 4)),
                }
            })
            .collect()
    };
    let vel_graph_local = graph(0);
    let vel_graph_world = graph(48);
    let mut visuals = Vec::new();
    let start = if view.visual_count > 1 {
        table(s, p, 196)?.ok_or("FX visuals missing")?
    } else {
        p.at(196)
    };
    for i in 0..usize::from(view.visual_count) {
        let slot = start.at(i * 4);
        visuals.push(match kind {
            0..=2 | 4..=5 => Visual::Material(slot),
            10 => Visual::Sound(name(s, slot)?),
            12 => Visual::Runner(name(s, slot)?),
            _ => Visual::None,
        });
    }
    let hint = |o| name(s, p.at(o)).map(|n| n.map(|n| format!("nx1/{n}")));
    let effect_on_impact_hint = hint(224)?;
    let effect_on_death_hint = hint(228)?;
    let effect_emitted_hint = hint(232)?;
    let edge = |n: &Option<String>| AssetEdge::unresolved_presence(n.is_some(), false);
    Ok((
        OwnedFxElemDef {
            view,
            raw,
            vel_samples,
            vel_graph_local,
            vel_graph_world,
            vis_samples,
            visuals: Vec::new(),
            effect_on_impact: edge(&effect_on_impact_hint),
            effect_on_impact_hint,
            effect_on_death: edge(&effect_on_death_hint),
            effect_on_death_hint,
            effect_emitted: edge(&effect_emitted_hint),
            effect_emitted_hint,
            has_extended: false,
            trail_def: None,
            spark_fountain_def: None,
        },
        visuals,
    ))
}

impl Effects {
    pub fn capture(&mut self, s: &ZoneStream<'_>, g: FxEffectGeometry) {
        let Some(name) = g
            .name
            .and_then(|p| s.cstr(p).ok())
            .filter(|n| !n.starts_with(','))
        else {
            return;
        };
        if g.counts.iter().sum::<usize>() == 0 {
            return;
        }
        let mut elements = Vec::new();
        let mut counts = [0; 3];
        if let Some(p) = g.elements {
            let mut index = 0;
            for group in 0..3 {
                for _ in 0..g.counts[group] {
                    match element(s, p.at(index * 348)) {
                        Ok((elem, visuals)) => {
                            let bytes = elem.raw.len()
                                + elem.vel_samples.len()
                                + elem.vis_samples.len()
                                + visuals.len() * 256
                                + 1024;
                            if self.bytes + bytes <= 16 * 1024 * 1024 {
                                self.bytes += bytes;
                                elements.push((group, elem, visuals));
                                counts[group] += 1;
                            } else {
                                self.gaps
                                    .push(format!("{name}[{index}]: effect budget exceeded"));
                            }
                        }
                        Err(e) => self.gaps.push(format!("{name}[{index}]: {e}")),
                    }
                    index += 1;
                }
            }
        }
        self.definitions.push(Definition {
            name: format!("nx1/{name}"),
            view: fx_iw4::FxEffectDefView {
                flags: g.flags,
                msec_looping_life: g.looping_life,
                looping_count: counts[0],
                one_shot_count: counts[1],
                emission_count: counts[2],
            },
            elements,
        });
    }

    pub fn materials(&self) -> HashSet<Ptr> {
        self.definitions
            .iter()
            .flat_map(|d| &d.elements)
            .flat_map(|(_, _, v)| v)
            .filter_map(|v| match v {
                Visual::Material(p) => Some(*p),
                _ => None,
            })
            .collect()
    }

    pub fn install(
        mut self,
        fx: &mut FxDefinitions,
        materials: &crate::MaterialDefinitions,
        slots: &HashMap<Ptr, usize>,
        stem: &str,
        namespace: AssetNamespace,
    ) -> String {
        let zone = ZoneOwner::intern(stem);
        fx.set_capture_zone(zone);
        let mut admitted = 0;
        let mut elem_count = 0;
        for def in self.definitions {
            let mut elems = Vec::new();
            let mut counts = [0; 3];
            for (group, mut elem, visuals) in def.elements {
                let mut resolved = Vec::new();
                let mut failed = false;
                for visual in visuals {
                    resolved.push(match visual {
                        Visual::Material(p) => match slots
                            .get(&p)
                            .and_then(|&i| materials.materials.get(i).map(|m| (i, m)))
                        {
                            Some((i, m)) => OwnedFxVisual::Material {
                                material: AssetEdge::bind_order(i, zone),
                                hint: Some(m.name.as_str().to_owned()),
                                material_namespace: m.namespace,
                                authored: AuthoredRef {
                                    slot: true,
                                    alias: false,
                                },
                            },
                            None => {
                                failed = true;
                                OwnedFxVisual::UnresolvedMaterial
                            }
                        },
                        Visual::Runner(n) => OwnedFxVisual::Runner {
                            edge: AssetEdge::unresolved_presence(n.is_some(), false),
                            hint: n.map(|n| format!("nx1/{n}")),
                        },
                        Visual::Sound(n) => OwnedFxVisual::Sound { hint: n },
                        Visual::None => OwnedFxVisual::None,
                    });
                }
                if failed {
                    self.gaps
                        .push(format!("{}: particle material unavailable", def.name));
                    continue;
                }
                elem.visuals = resolved;
                elems.push(elem);
                counts[group] += 1;
            }
            if elems.is_empty() {
                continue;
            }
            let view = fx_iw4::FxEffectDefView {
                looping_count: counts[0],
                one_shot_count: counts[1],
                emission_count: counts[2],
                ..def.view
            };
            let mut header_raw = vec![0; fx_iw4::FX_EFFECT_DEF_SIZE];
            for (at, v) in [
                (4, view.flags),
                (12, view.msec_looping_life),
                (16, view.looping_count),
                (20, view.one_shot_count),
                (24, view.emission_count),
            ] {
                header_raw[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            elem_count += elems.len();
            admitted += 1;
            fx.insert_owned(OwnedFxEffectDef {
                namespace,
                name: def.name,
                view,
                header_raw,
                elems,
            });
        }
        fx.resolve_nested_edges();
        format!(
            "NX1 map effects: {admitted} definitions, {elem_count} elements; {} gaps ({})",
            self.gaps.len(),
            self.gaps
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        )
    }
}
