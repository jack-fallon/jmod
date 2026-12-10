//! COD4 (IW3) effects. `FxEffectDef` (32 bytes) and `FxElemDef` (252) have
//! MW2's 32-bit layout field for field, so the bytes go through MW2's parsers;
//! only the element types past CLOUD move (MW2 inserted the two spark types),
//! and trails carry a split distance where MW2 keeps its inverse.

use fastfile_iw3::{Ptr, ZonePtr, ZoneStream};
use fx_iw4::{FX_EFFECT_DEF_SIZE, FX_ELEM_DEF_STRIDE, FxTrailVertex, fx_effect_def_view, fx_elem_def_view};

use super::{
    FxCatalog, FxElemMaterial, OwnedFxEffectDef, OwnedFxElemDef, OwnedFxTrailDef, OwnedFxVisual,
    capture_named_child, elem_type, mark_pair, model_visual, parse_vel_graph_channel,
    runner_visual, sound_visual,
};
use crate::graph_support::{AssetEdgeFromPtrs, AuthoredRef};
use crate::material_catalog::MaterialCatalog;

const FX_ELEM_VEL_STATE_SAMPLE: usize = 96;
const FX_ELEM_VIS_STATE_SAMPLE: usize = 48;
const FX_TRAIL_VERTEX: usize = 20;

/// WaW's `FxElemDef` is COD4's with `windInfluence` (4 bytes) before
/// `elemType`; fields from there on sit 4 bytes later.
const T4_WIND_INFLUENCE: usize = 176;
const T4_FX_ELEM_DEF_STRIDE: usize = 256;

fn is_t4(s: &ZoneStream<'_>) -> bool {
    s.shape() == fastfile_iw3::ZoneShape::T4
}

/// A COD4 `FxElemDef` field offset in this zone's element.
fn elem_field(s: &ZoneStream<'_>, iw3: usize) -> usize {
    if is_t4(s) && iw3 >= T4_WIND_INFLUENCE {
        iw3 + 4
    } else {
        iw3
    }
}

/// WaW element type -> COD4's (WaW inserted LINE after TAIL; lines draw
/// as tails).
fn iw3_elem_type_from_t4(t4: u8) -> u8 {
    match t4 {
        0..=2 => t4,
        3 => 2,
        other => other - 1,
    }
}

/// COD4 element type -> MW2's numbering.
fn mw2_elem_type(iw3: u8) -> u8 {
    match iw3 {
        0..=4 => iw3,
        other => other + 2,
    }
}

fn iw4(p: Ptr) -> fastfile_iw4::Ptr {
    fastfile_iw4::Ptr {
        block: p.block,
        offset: p.offset,
    }
}

fn target(s: &ZoneStream<'_>, slot: Ptr) -> Option<Ptr> {
    match s.ptr_at(slot, 0).ok()? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    }
}

fn name_at(s: &ZoneStream<'_>, p: Ptr, field: usize) -> String {
    target(s, p.at(field))
        .and_then(|q| s.cstr(q).ok())
        .unwrap_or("")
        .to_owned()
}

fn copy_array(s: &ZoneStream<'_>, parent: Ptr, field: usize, count: usize, stride: usize) -> Vec<u8> {
    if count == 0 {
        return Vec::new();
    }
    target(s, parent.at(field))
        .and_then(|arr| s.slice_at(arr, 0, count * stride).ok())
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}

fn material_visual(s: &ZoneStream<'_>, materials: &MaterialCatalog, slot: Ptr) -> OwnedFxVisual {
    let alias = target(s, slot);
    let index = materials
        .material_index(iw4(slot))
        .or_else(|| alias.and_then(|q| materials.material_index(iw4(q))));
    let hint = index
        .and_then(|i| materials.materials.get(i.get()).map(|m| m.name.to_string()))
        .filter(|n| !n.is_empty());
    OwnedFxVisual::Material {
        material: FxElemMaterial::unresolved_for(Some(iw4(slot)), alias.map(iw4)),
        hint,
        material_namespace: materials.capture_ns(),
        authored: AuthoredRef::from_ptrs(Some(iw4(slot)), alias.map(iw4)),
    }
}

impl FxCatalog {
    /// A COD4 `FxEffectDef` the walker just finished. `model_name` names an
    /// XModel by the slot it loaded at (COD4 headers sit in the TEMP block).
    pub fn capture_iw3(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        materials: &MaterialCatalog,
        model_name: &dyn Fn(Ptr) -> Option<String>,
    ) {
        let name = name_at(s, header, 0);
        // WaW adds `efPriority` before `elemDefs` (at 32, not 28).
        let t4 = is_t4(s);
        let elem_defs_at = if t4 { 32 } else { 28 };
        let header_raw: Vec<u8> = if t4 {
            match (s.slice_at(header, 0, 28), s.slice_at(header, 32, 4)) {
                (Ok(head), Ok(tail)) => [head, tail].concat(),
                _ => {
                    self.capture_gaps += 1;
                    return;
                }
            }
        } else {
            match s.slice_at(header, 0, FX_EFFECT_DEF_SIZE) {
                Ok(raw) => raw.to_vec(),
                Err(_) => {
                    self.capture_gaps += 1;
                    return;
                }
            }
        };
        let header_raw = &header_raw[..];
        let Some(view) = fx_effect_def_view(header_raw).filter(|_| !name.is_empty()) else {
            self.capture_gaps += 1;
            return;
        };
        let count = (view.looping_count + view.one_shot_count + view.emission_count).max(0) as usize;
        let mut elems = Vec::with_capacity(count);
        if count > 0 {
            let Some(arr) = target(s, header.at(elem_defs_at)) else {
                self.capture_gaps += 1;
                return;
            };
            let stride = if t4 { T4_FX_ELEM_DEF_STRIDE } else { FX_ELEM_DEF_STRIDE };
            for i in 0..count {
                match capture_elem_iw3(s, arr.at(i * stride), materials, model_name) {
                    Some(elem) => elems.push(elem),
                    None => {
                        self.capture_gaps += 1;
                        return;
                    }
                }
            }
        }
        self.last_captured = Some(name.clone());
        let namespace = self.capture_ns;
        self.insert_owned(OwnedFxEffectDef {
            namespace,
            name,
            view,
            header_raw: header_raw.to_vec(),
            elems,
        });
    }
}

fn capture_elem_iw3(
    s: &ZoneStream<'_>,
    p: Ptr,
    materials: &MaterialCatalog,
    model_name: &dyn Fn(Ptr) -> Option<String>,
) -> Option<OwnedFxElemDef> {
    let mut raw = if is_t4(s) {
        let head = s.slice_at(p, 0, T4_WIND_INFLUENCE).ok()?;
        let tail = s
            .slice_at(p, T4_WIND_INFLUENCE + 4, FX_ELEM_DEF_STRIDE - T4_WIND_INFLUENCE)
            .ok()?;
        let mut raw = [head, tail].concat();
        raw[176] = iw3_elem_type_from_t4(raw[176]);
        raw
    } else {
        s.slice_at(p, 0, FX_ELEM_DEF_STRIDE).ok()?.to_vec()
    };
    raw[176] = mw2_elem_type(raw[176]);
    let o = |off: usize| elem_field(s, off);
    let view = fx_elem_def_view(&raw)?;
    let vel_count = view.vel_interval_count as usize + 1;
    let vis_count = view.vis_state_interval_count as usize + 1;
    let vel_samples = copy_array(s, p, o(180), vel_count, FX_ELEM_VEL_STATE_SAMPLE);
    let vis_samples = copy_array(s, p, o(184), vis_count, FX_ELEM_VIS_STATE_SAMPLE);
    let visuals = capture_visuals_iw3(s, p, view.elem_type, view.visual_count as usize, materials, model_name);
    let (effect_on_impact, effect_on_impact_hint) = capture_named_child(name_at(s, p, o(216)));
    let (effect_on_death, effect_on_death_hint) = capture_named_child(name_at(s, p, o(220)));
    let (effect_emitted, effect_emitted_hint) = capture_named_child(name_at(s, p, o(224)));
    let trail = target(s, p.at(o(244)));
    let trail_def = trail
        .filter(|_| view.elem_type == elem_type::TRAIL)
        .and_then(|trail| capture_trail_iw3(s, trail));
    Some(OwnedFxElemDef {
        vel_graph_local: parse_vel_graph_channel(&vel_samples, vel_count, false),
        vel_graph_world: parse_vel_graph_channel(&vel_samples, vel_count, true),
        view,
        raw,
        vel_samples,
        vis_samples,
        visuals,
        effect_on_impact,
        effect_on_impact_hint,
        effect_on_death,
        effect_on_death_hint,
        effect_emitted,
        effect_emitted_hint,
        has_extended: trail.is_some(),
        trail_def,
        spark_fountain_def: None,
    })
}

fn capture_trail_iw3(s: &ZoneStream<'_>, trail: Ptr) -> Option<OwnedFxTrailDef> {
    let i32_at = |off| s.i32_at(trail, off).ok();
    let split = i32_at(8)?;
    let vert_count = i32_at(12)?.max(0) as usize;
    let ind_count = i32_at(20)?.max(0) as usize;
    let verts = copy_array(s, trail, 16, vert_count, FX_TRAIL_VERTEX)
        .chunks_exact(FX_TRAIL_VERTEX)
        .map(|c| {
            let f = |at: usize| f32::from_le_bytes(c[at..at + 4].try_into().expect("vertex"));
            FxTrailVertex {
                pos: [f(0), f(4)],
                normal: [f(8), f(12)],
                tex_coord: f(16),
            }
        })
        .collect();
    let inds = copy_array(s, trail, 24, ind_count, 2)
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(OwnedFxTrailDef {
        scroll_time_msec: i32_at(0)?,
        repeat_dist: i32_at(4)?,
        inv_split_dist: if split > 0 { 1.0 / split as f32 } else { 0.0 },
        inv_split_arc_dist: 0.0,
        inv_split_time: 0.0,
        verts,
        inds,
    })
}

fn capture_visuals_iw3(
    s: &ZoneStream<'_>,
    p: Ptr,
    t: u8,
    visual_count: usize,
    materials: &MaterialCatalog,
    model_name: &dyn Fn(Ptr) -> Option<String>,
) -> Vec<OwnedFxVisual> {
    let vis = p.at(elem_field(s, 188));
    if matches!(t, elem_type::OMNI_LIGHT | elem_type::SPOT_LIGHT) || visual_count == 0 {
        return vec![OwnedFxVisual::None];
    }
    // Several visuals sit in an array of 4-byte refs (8 for decal pairs);
    // one sits in place.
    let slots: Vec<Ptr> = if t == elem_type::DECAL || visual_count > 1 {
        let stride = if t == elem_type::DECAL { 8 } else { 4 };
        match target(s, vis) {
            Some(arr) => (0..visual_count).map(|i| arr.at(i * stride)).collect(),
            None => return (0..visual_count).map(|_| OwnedFxVisual::None).collect(),
        }
    } else {
        vec![vis]
    };
    let model = |slot: Ptr| {
        model_name(slot)
            .or_else(|| target(s, slot).and_then(&model_name))
            .or_else(|| target(s, slot).map(|body| name_at(s, body, 0)))
    };
    slots
        .into_iter()
        .map(|slot| match t {
            elem_type::DECAL => mark_pair(
                material_visual(s, materials, slot),
                material_visual(s, materials, slot.at(4)),
            ),
            elem_type::MODEL => model_visual(model(slot)),
            elem_type::RUNNER => runner_visual(name_at(s, slot, 0)),
            elem_type::SOUND => sound_visual(name_at(s, slot, 0)),
            _ if t <= elem_type::CLOUD => material_visual(s, materials, slot),
            _ => OwnedFxVisual::None,
        })
        .collect()
}
