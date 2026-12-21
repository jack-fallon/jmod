//! CoD Online's characters. CoD Online has no whole soldier models: a
//! character is put together from parts, one per slot, each a model skinned
//! to the same player skeleton (`hea_` head, `fja_` jacket, `fpa_` trousers,
//! `han_` gloves, `boo_` boots, and the optional `ves_` vest, `bar_` rig,
//! `heg_` headgear, `eye_` eyewear, `elp_`/`knp_` elbow and knee pads).
//! The parts are models in `common_gametype_mp` whose surfaces live in the
//! model packs, and `mp/cocharitems/<slot>.csv` lists which part model each
//! item is for a gender (`m`, `f`, `s` shared), a side (`tf` Task Force,
//! `sc`, `zm` zombies, `ss` shared) and a map environment (`arc`, `des`,
//! `urb`, `woo`, `sss` any).
//!
//! jmod draws a soldier as one body model, so [`compose`] merges a
//! character's parts into one: the bones of all of them by name, and every
//! part's surfaces skinned to those bones.

use std::collections::HashMap;
use std::sync::Arc;

use asset_model::{BoneBind, ModelSkel, SharedXModelSurfaces, VertSkin};
use bevy::math::{Quat, Vec3};
use fastfile_iw4::{ScriptStrings, ZoneStream};

/// The part slots, by their model prefix.
pub const SLOTS: [&str; 11] = [
    "hea", "heg", "fja", "fpa", "ves", "han", "boo", "eye", "elp", "knp", "bar",
];

/// Whether `name` is a third-person character part (first-person sleeves
/// and gloves end in `_vmchar`).
pub fn is_part_model(name: &str) -> bool {
    let name = name.trim_start_matches(',');
    !name.contains("_vmchar")
        && name
            .split_once('_')
            .is_some_and(|(slot, _)| SLOTS.contains(&slot))
}

/// Captures the character parts a walk of `common_gametype_mp` meets.
pub(crate) struct PartCapture {
    files: Arc<asset_transport::CodolModelFiles>,
    shared: SharedXModelSurfaces,
    pub parts: HashMap<String, ModelSkel>,
    /// First-person sleeves (`fja_…_vmchar_…`) and gloves
    /// (`han_…_vmchar_…`).
    pub arms: HashMap<String, ModelSkel>,
    pub failed: Vec<String>,
}

/// Whether `name` is a first-person sleeve or glove model.
pub fn is_arms_part(name: &str) -> bool {
    let name = name.trim_start_matches(',');
    name.contains("_vmchar") && (name.starts_with("fja_") || name.starts_with("han_"))
}

impl PartCapture {
    pub(crate) fn new(files: Arc<asset_transport::CodolModelFiles>) -> Self {
        Self {
            files,
            shared: SharedXModelSurfaces::default(),
            parts: HashMap::new(),
            arms: HashMap::new(),
            failed: Vec::new(),
        }
    }

    pub(crate) fn capture(
        &mut self,
        stream: &ZoneStream<'_>,
        materials: &crate::MaterialCatalog,
        strings: &ScriptStrings,
    ) {
        let Some(geometry) = stream.xmodel() else {
            return;
        };
        let Some(name) = geometry.name.and_then(|p| stream.cstr(p).ok()) else {
            return;
        };
        let arms = is_arms_part(name);
        if !arms && !is_part_model(name) {
            return;
        }
        let name = name.trim_start_matches(',').to_owned();
        for lod in 0..4 {
            if geometry.lod_xsurfaces[lod].is_some() || geometry.lod_numsurfs[lod] == 0 {
                continue;
            }
            let Some(surfaces) = geometry.lod_surface_names[lod]
                .and_then(|p| stream.cstr(p).ok())
                .map(|name| name.trim_start_matches(','))
            else {
                continue;
            };
            if self.shared.contains(surfaces) {
                continue;
            }
            if let Some(Ok(bytes)) = self.files.read(surfaces) {
                self.shared.insert_codol_file(surfaces, &bytes);
            }
        }
        match asset_model::capture_untyped_skel_shared(
            stream,
            strings,
            geometry,
            Some(materials),
            &self.shared,
        ) {
            Some(skel) if arms => {
                self.arms.insert(name, skel);
            }
            Some(skel) => {
                self.parts.insert(name, skel);
            }
            None => self.failed.push(name),
        }
    }
}

/// Every part's bones, joined into one skeleton: each bone's true parent
/// and a bind pose for bones a character's own parts lack. A part names a
/// bone's nearest ancestor that it has itself (often `tag_origin`), so the
/// true parent is the candidate that all the others are ancestors of.
pub(crate) struct Hierarchy {
    parent: HashMap<String, String>,
    bind: HashMap<String, BoneBind>,
}

impl Hierarchy {
    pub(crate) fn new(parts: &HashMap<String, ModelSkel>) -> Self {
        let mut candidates: HashMap<String, Vec<String>> = HashMap::new();
        let mut bind = HashMap::new();
        let mut names: Vec<&String> = parts.keys().collect();
        names.sort();
        for name in names {
            let part = &parts[name];
            for (bone, bone_name) in part.bone_names.iter().enumerate() {
                bind.entry(bone_name.clone()).or_insert(part.bones[bone]);
                if let Some(parent) = part.parent_of(bone) {
                    let list = candidates.entry(bone_name.clone()).or_default();
                    let parent = &part.bone_names[parent];
                    if !list.contains(parent) {
                        list.push(parent.clone());
                    }
                }
            }
        }
        fn ancestors(
            bone: &str,
            candidates: &HashMap<String, Vec<String>>,
            out: &mut std::collections::HashSet<String>,
        ) {
            for parent in candidates.get(bone).into_iter().flatten() {
                if out.insert(parent.clone()) {
                    ancestors(parent, candidates, out);
                }
            }
        }
        let mut parent = HashMap::new();
        for (bone, list) in &candidates {
            let chosen = list.iter().find(|candidate| {
                let mut above = std::collections::HashSet::new();
                ancestors(candidate, &candidates, &mut above);
                list.iter()
                    .all(|other| other == *candidate || above.contains(other))
            });
            if let Some(chosen) = chosen.or(list.first()) {
                parent.insert(bone.clone(), chosen.clone());
            }
        }
        Self { parent, bind }
    }

    fn depth(&self, bone: &str) -> usize {
        let mut depth = 0;
        let mut at = bone;
        while let Some(parent) = self.parent.get(at) {
            depth += 1;
            at = parent;
            if depth > 255 {
                break;
            }
        }
        depth
    }
}

fn quat_of(bind: &BoneBind) -> Quat {
    Quat::from_xyzw(bind.quat[0], bind.quat[1], bind.quat[2], bind.quat[3]).normalize()
}

fn quat16(q: Quat) -> [i16; 4] {
    let q = if q.w < 0.0 { -q } else { q };
    [q.x, q.y, q.z, q.w].map(|v| (v * 32767.0).round().clamp(-32767.0, 32767.0) as i16)
}

fn bit(bits: &[u32; 6], index: usize) -> bool {
    index < 192 && bits[index / 32] & (0x8000_0000 >> (index % 32)) != 0
}

fn set_bit(bits: &mut [u32; 6], index: usize) {
    if index < 192 {
        bits[index / 32] |= 0x8000_0000 >> (index % 32);
    }
}

/// How far a part's own local bind pose is from the one [`compose`] works
/// out for the same bone and parent (a check on the merge).
#[derive(Default, Debug)]
pub struct ComposeCheck {
    pub rotation: f32,
    pub translation: f32,
}

/// One model of the `parts` named, merged as described in the module notes.
/// The first part that has a bone gives its bind pose.
pub(crate) fn compose(
    name: &str,
    part_names: &[&str],
    parts: &HashMap<String, ModelSkel>,
    hierarchy: &Hierarchy,
    check: &mut ComposeCheck,
) -> Result<ModelSkel, String> {
    let chosen: Vec<&ModelSkel> = part_names
        .iter()
        .map(|part| parts.get(*part).ok_or_else(|| format!("no part `{part}`")))
        .collect::<Result<_, _>>()?;
    let base = *chosen.first().ok_or("no parts")?;

    // The bones: every chosen part's, and their ancestors, root first and
    // each parent before its children.
    let mut wanted: Vec<String> = Vec::new();
    let add = |bone: &str, wanted: &mut Vec<String>| {
        let mut at = Some(bone.to_owned());
        while let Some(bone) = at {
            if wanted.contains(&bone) {
                break;
            }
            at = hierarchy.parent.get(&bone).cloned();
            wanted.push(bone);
        }
    };
    for part in &chosen {
        for bone in &part.bone_names {
            add(bone, &mut wanted);
        }
    }
    let first_seen: HashMap<String, usize> = wanted
        .iter()
        .enumerate()
        .map(|(i, b)| (b.clone(), i))
        .collect();
    let mut order = wanted.clone();
    order.sort_by_key(|bone| (hierarchy.depth(bone), first_seen[bone]));
    if hierarchy.parent.contains_key(&order[0])
        || order
            .iter()
            .skip(1)
            .any(|b| !hierarchy.parent.contains_key(b))
    {
        return Err(format!("{name}: the parts do not share one root bone"));
    }
    if order.len() > 192 {
        return Err(format!("{name}: {} bones", order.len()));
    }
    let index: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, b)| (b.as_str(), i))
        .collect();

    let bones: Vec<BoneBind> = order
        .iter()
        .map(|bone| {
            chosen
                .iter()
                .find_map(|part| {
                    let at = part.bone_names.iter().position(|n| n == bone)?;
                    Some(part.bones[at])
                })
                .or_else(|| hierarchy.bind.get(bone).copied())
                .ok_or_else(|| format!("{name}: no bind pose for `{bone}`"))
        })
        .collect::<Result<_, _>>()?;
    let mut parent_list = Vec::with_capacity(order.len() - 1);
    let mut quats = Vec::with_capacity(order.len() - 1);
    let mut trans = Vec::with_capacity(order.len() - 1);
    for (child, bone) in order.iter().enumerate().skip(1) {
        let parent = index[hierarchy.parent[bone].as_str()];
        parent_list
            .push(u8::try_from(child - parent).map_err(|_| format!("{name}: deep bone {bone}"))?);
        let (pq, pt) = (
            quat_of(&bones[parent]),
            Vec3::from_array(bones[parent].trans),
        );
        let (q, t) = (quat_of(&bones[child]), Vec3::from_array(bones[child].trans));
        let local_q = pq.inverse() * q;
        let local_t = pq.inverse() * (t - pt);
        // A part with the same bone under the same parent keeps its own
        // stored pose (first-person arms' tags differ from their bind).
        let mut stored = None;
        for part in &chosen {
            let Some(at) = part.bone_names.iter().position(|n| n == bone) else {
                continue;
            };
            let Some(pose) = part.pose.as_ref() else {
                continue;
            };
            let Some(own_parent) = part.parent_of(at) else {
                continue;
            };
            if part.bone_names[own_parent] != hierarchy.parent[bone] || at < pose.num_root_bones {
                continue;
            }
            let row = at - pose.num_root_bones;
            let (Some(stored_q), Some(stored_t)) = (pose.quats.get(row), pose.trans.get(row))
            else {
                continue;
            };
            let sq = Quat::from_xyzw(
                f32::from(stored_q[0]) / 32767.0,
                f32::from(stored_q[1]) / 32767.0,
                f32::from(stored_q[2]) / 32767.0,
                f32::from(stored_q[3]) / 32767.0,
            )
            .normalize();
            check.rotation = check.rotation.max(sq.angle_between(local_q));
            check.translation = check
                .translation
                .max((Vec3::from_array(*stored_t) - local_t).length());
            stored = Some((*stored_q, *stored_t));
            break;
        }
        match stored {
            Some((q, t)) => {
                quats.push(q);
                trans.push(t);
            }
            None => {
                quats.push(quat16(local_q));
                trans.push(local_t.to_array());
            }
        }
    }

    // Surfaces, LOD by LOD; a part with fewer LODs repeats its last.
    let lods_of = |part: &ModelSkel| {
        part.lod_surf_span
            .iter()
            .filter(|(_, n)| *n > 0)
            .count()
            .max(1)
    };
    let num_lods = chosen.iter().map(|part| lods_of(part)).max().unwrap_or(1);
    let mut out = ModelSkel {
        name: name.to_owned(),
        bones,
        bone_collision: vec![None; order.len()],
        bone_names: order.clone(),
        tag_view: index.get("tag_view").copied(),
        tag_weapon: index.get("tag_weapon").copied(),
        pose: None,
        positions: Vec::new(),
        normals: Vec::new(),
        colors: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        surface_materials: Vec::new(),
        surface_vertex_ranges: Vec::new(),
        surface_index_ranges: Vec::new(),
        surface_part_bits: Vec::new(),
        surface_deformed: Vec::new(),
        surface_vert_list_count: Vec::new(),
        vert_skin: Vec::new(),
        rigid_verts: 0,
        blend_verts: 0,
        packed_vertices: Vec::new(),
        radius: None,
        bounds: None,
        contents: base.contents,
        coll_lod: base.coll_lod,
        coll_surfs: base.coll_surfs.clone(),
        mount_tag: None,
        lod: None,
        lod_smc: None,
        lod_part_bits: None,
        lod_surf_span: [(0, 0); 4],
    };
    let remaps: Vec<Vec<u16>> = chosen
        .iter()
        .map(|part| {
            part.bone_names
                .iter()
                .map(|bone| index[bone.as_str()] as u16)
                .collect()
        })
        .collect();
    for (part, remap) in chosen.iter().zip(&remaps) {
        for (bone, collision) in part.bone_collision.iter().enumerate() {
            if let Some(collision) = collision
                && out.bone_collision[usize::from(remap[bone])].is_none()
            {
                out.bone_collision[usize::from(remap[bone])] = Some(collision.clone());
            }
        }
    }
    for lod in 0..num_lods {
        let start = out.surface_vertex_ranges.len();
        for (part, remap) in chosen.iter().zip(&remaps) {
            let own = lod.min(lods_of(part) - 1) as u8;
            for surface in part.surfaces_for_lod(own) {
                let (v, vn) = part.surface_vertex_ranges[surface];
                let (ix, ixn) = part.surface_index_ranges[surface];
                let vertex_base = out.positions.len();
                let index_start = out.indices.len();
                out.positions.extend_from_slice(&part.positions[v..v + vn]);
                out.normals.extend_from_slice(&part.normals[v..v + vn]);
                out.colors.extend_from_slice(&part.colors[v..v + vn]);
                out.uvs.extend_from_slice(&part.uvs[v..v + vn]);
                out.packed_vertices
                    .extend_from_slice(&part.packed_vertices[v..v + vn]);
                for skin in &part.vert_skin[v..v + vn] {
                    let mut skin: VertSkin = *skin;
                    for (bone, weight) in skin.bones.iter_mut().zip(skin.weights) {
                        if weight != 0.0 || *bone != 0 {
                            *bone = remap.get(usize::from(*bone)).copied().unwrap_or(0);
                        }
                    }
                    if skin.weights[1] == 0.0 && skin.weights[0] == 1.0 {
                        out.rigid_verts += 1;
                    } else {
                        out.blend_verts += 1;
                    }
                    out.vert_skin.push(skin);
                }
                out.indices.extend(
                    part.indices[ix..ix + ixn]
                        .iter()
                        .map(|i| (*i as usize - v + vertex_base) as u32),
                );
                out.surface_vertex_ranges.push((vertex_base, vn));
                out.surface_index_ranges.push((index_start, ixn));
                let mut bits = [0u32; 6];
                for (bone, new) in remap.iter().enumerate() {
                    if bit(&part.surface_part_bits[surface], bone) {
                        set_bit(&mut bits, usize::from(*new));
                    }
                }
                out.surface_part_bits.push(bits);
                out.surface_deformed.push(part.surface_deformed[surface]);
                out.surface_vert_list_count
                    .push(part.surface_vert_list_count[surface]);
                out.surface_materials.push(part.surface_materials[surface]);
            }
        }
        let count = out.surface_vertex_ranges.len() - start;
        out.lod_surf_span[lod] = (
            u16::try_from(start).map_err(|_| format!("{name}: too many surfaces"))?,
            u16::try_from(count).map_err(|_| format!("{name}: too many surfaces"))?,
        );
    }

    // Bounds and radius from the first LOD.
    let lod0 = out.surfaces_for_lod(0);
    let (mut lo, mut hi, mut radius) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN), 0.0f32);
    for surface in lod0 {
        let (v, vn) = out.surface_vertex_ranges[surface];
        for p in &out.positions[v..v + vn] {
            let p = Vec3::from_array(*p);
            lo = lo.min(p);
            hi = hi.max(p);
            radius = radius.max(p.length());
        }
    }
    if lo.x <= hi.x {
        out.bounds = Some((((lo + hi) * 0.5).to_array(), ((hi - lo) * 0.5).to_array()));
        out.radius = Some(radius);
    }
    out.lod = Some(match base.lod {
        Some(asset_model::ModelLodSelector::Iw4 {
            lod_start,
            lod_dist,
            ..
        }) => asset_model::ModelLodSelector::Iw4 {
            lod_start,
            num_lods: num_lods as u8,
            lod_dist,
        },
        _ => asset_model::ModelLodSelector::Iw4 {
            lod_start: 0,
            num_lods: num_lods as u8,
            lod_dist: [0.0; 4],
        },
    });
    let base_pose = base
        .pose
        .as_ref()
        .ok_or_else(|| format!("{name}: `{}` has no pose", base.name))?;
    let mut no_scale = [0u32; 6];
    for (part, remap) in chosen.iter().zip(&remaps) {
        if let Some(pose) = part.pose.as_ref() {
            for (bone, new) in remap.iter().enumerate() {
                if bit(&pose.no_scale_part_bits, bone) {
                    set_bit(&mut no_scale, usize::from(*new));
                }
            }
        }
    }
    out.pose = Some(xmodel_runtime::ModelPoseSrc {
        name: name.to_owned(),
        num_bones: order.len(),
        num_root_bones: 1,
        scale: base_pose.scale,
        no_scale_part_bits: no_scale,
        bone_names: order,
        parent_list,
        quats,
        trans,
        base_mat: out
            .bones
            .iter()
            .map(|b| (quat_of(b), Vec3::from_array(b.trans)))
            .collect(),
        root_rest: None,
        // CoD Online's face rig is not MW2's: its face keeps its bind pose.
        face_from_anims: false,
    });
    Ok(out)
}

/// The environments a map can have, and the sides: (`tf` allies, `sc`
/// axis).
pub const ENVIRONMENTS: [&str; 4] = ["urb", "des", "arc", "woo"];
const SIDES: [(&str, bool); 2] = [("tf", false), ("sc", true)];

/// The slots a character wears, base first (its first part gives the
/// skeleton its bind pose and LOD distances), and the item a rig prefers.
const WORN: [&str; 8] = ["fja", "fpa", "hea", "han", "boo", "ves", "bar", "heg"];
const RIG: &str = "assault";

/// The weapon classes with a rig of their own: each vest family's assault
/// rig has a sibling per class (`bar_spcsassault_…` → `bar_spcssmg_…`).
const CLASS_RIGS: [(&str, asset_model::KitClass); 5] = [
    ("smg", asset_model::KitClass::Smg),
    ("lmg", asset_model::KitClass::Lmg),
    ("sniper", asset_model::KitClass::Sniper),
    ("shotgun", asset_model::KitClass::Shotgun),
    ("shield", asset_model::KitClass::Riot),
];

/// One merged character, its surfaces' materials by key.
pub(crate) struct Character {
    pub name: String,
    pub axis: bool,
    pub environment: &'static str,
    /// The weapon class it dresses for; `None` for the side's own kit.
    pub class: Option<asset_model::KitClass>,
    /// Its first-person arms ([`Arms`]), when they were built.
    pub arms: Option<String>,
    pub skel: ModelSkel,
    pub keys: Vec<Option<crate::MaterialKey>>,
}

/// A side's first-person arms for an environment: its jacket's sleeves
/// (bare hands in the character's skin tone) with its gloves over them.
pub(crate) struct Arms {
    pub name: String,
    pub skel: ModelSkel,
    pub keys: Vec<Option<crate::MaterialKey>>,
}

/// What [`build`] makes.
#[derive(Default)]
pub(crate) struct Built {
    pub characters: Vec<Character>,
    pub arms: Vec<Arms>,
}

/// The first-person arms' name: `viewhands_` makes them arms.
pub fn arms_name(side: &str, environment: &str) -> String {
    format!("viewhands_codol_{side}_m_{environment}")
}

/// The material keys of `skel`'s surfaces, from `materials`' rows.
fn keys_of(
    skel: &ModelSkel,
    materials: &crate::MaterialCatalog,
) -> Vec<Option<crate::MaterialKey>> {
    skel.surface_materials
        .iter()
        .map(|local| {
            let row = materials.materials.get(local.as_ref()?.get())?;
            Some(crate::MaterialKey {
                namespace: row.namespace,
                name: row.name.as_str().to_owned(),
            })
        })
        .collect()
}

/// The first-person model a part's table row names (its fifth column),
/// when captured.
fn first_person_of(
    table: &crate::CapturedStringTable,
    model: &str,
    arms: &HashMap<String, ModelSkel>,
) -> Option<String> {
    (0..table.rows as i32)
        .find(|&row| table.cell(row, 3) == model)
        .map(|row| table.cell(row, 4).trim_start_matches(',').to_owned())
        .filter(|vm| arms.contains_key(vm))
}

/// The body name a character goes by: `mp_body_complete_` makes it a
/// wearable body with its head built in.
pub fn character_name(side: &str, environment: &str) -> String {
    format!("mp_body_complete_codol_{side}_m_{environment}")
}

/// A character's label: `mp_body_complete_codol_tf_m_urb` →
/// `TASK FORCE (URBAN)`, `…_urb_smg` → `TASK FORCE (URBAN, SMG)`; `None`
/// for any other model.
pub fn character_label(name: &str) -> Option<String> {
    let rest = name.strip_prefix("mp_body_complete_codol_")?;
    let mut tags = rest.split('_');
    let side = match tags.next()? {
        "tf" => "TASK FORCE",
        "sc" => "SHADOW COMPANY",
        other => other,
    };
    let environment = match tags.nth(1)? {
        "urb" => "URBAN",
        "des" => "DESERT",
        "arc" => "ARCTIC",
        "woo" => "WOODLAND",
        other => other,
    };
    Some(match tags.next() {
        Some(class) => format!("{side} ({environment}, {})", class.to_ascii_uppercase()),
        None => format!("{side} ({environment})"),
    })
}

/// The environment a CoD Online map dresses its soldiers for, from its
/// name (CoD Online keeps it in map scripts jmod does not run).
pub fn map_environment(map: &str) -> &'static str {
    let map = map.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| map.contains(word));
    if any(&["arctic", "derail", "subbase", "storm_spring", "carbon"]) {
        "arc"
    } else if any(&[
        "afghan",
        "desert",
        "mideast",
        "tunisia",
        "dome",
        "showdown",
        "wasteland",
        "qadeem",
        "bloc",
    ]) {
        "des"
    } else if any(&[
        "tropical",
        "fav",
        "jungle",
        "overgrown",
        "village",
        "ambush",
        "estate",
        "woods",
        "liberation",
    ]) {
        "woo"
    } else {
        "urb"
    }
}

/// The part model `slot`'s table offers for a side and environment: the
/// first row that fits (gender `m` or shared, the side or shared, the
/// environment or any) and was captured.
fn pick(
    table: &crate::CapturedStringTable,
    side: &str,
    environment: &str,
    parts: &HashMap<String, ModelSkel>,
    prefer: Option<&str>,
) -> Option<String> {
    let rows: Vec<(String, String)> = (0..table.rows as i32)
        .filter_map(|row| {
            let item = table.cell(row, 0);
            let mut tags = table.cell(row, 2).split_whitespace();
            let (gender, row_side, row_env) = (tags.next()?, tags.next()?, tags.next()?);
            let model = table.cell(row, 3);
            (matches!(gender, "m" | "s")
                && (row_side == side || row_side == "ss")
                && (row_env == environment || row_env == "sss")
                && parts.contains_key(model))
            .then(|| (item.to_owned(), model.to_owned()))
        })
        .collect();
    prefer
        .and_then(|word| rows.iter().find(|(item, _)| item.contains(word)))
        .or(rows.first())
        .map(|(_, model)| model.clone())
}

/// Every side's character for every environment, merged from `parts` by
/// the `mp/cocharitems/` tables.
pub(crate) fn build(
    parts: &PartCapture,
    tables: &[crate::CapturedStringTable],
    materials: &crate::MaterialCatalog,
    report: &mut Vec<String>,
) -> Built {
    let hierarchy = Hierarchy::new(&parts.parts);
    let arms_hierarchy = Hierarchy::new(&parts.arms);
    let mut built_arms = Vec::new();
    // The arms' tags sit away from their bind pose, so they keep their
    // stored poses and are checked apart from the bodies.
    let mut arms_check = ComposeCheck::default();
    let table = |slot: &str| {
        tables.iter().find(|t| {
            t.name
                .eq_ignore_ascii_case(&format!("mp/cocharitems/{slot}.csv"))
        })
    };
    let mut out = Vec::new();
    let mut check = ComposeCheck::default();
    for environment in ENVIRONMENTS {
        for (side, axis) in SIDES {
            let chosen: Vec<String> = WORN
                .iter()
                .filter_map(|slot| {
                    let prefer = (*slot == "bar").then_some(RIG);
                    pick(table(slot)?, side, environment, &parts.parts, prefer)
                })
                .collect();
            // First-person arms: the jacket's sleeves, then the gloves'.
            let worn_arms: Vec<String> = ["fja", "han"]
                .iter()
                .filter_map(|slot| {
                    let part = chosen.iter().find(|p| p.starts_with(&format!("{slot}_")))?;
                    first_person_of(table(slot)?, part, &parts.arms)
                })
                .collect();
            let arms = worn_arms
                .first()
                .filter(|p| p.starts_with("fja_"))
                .and_then(|_| {
                    let name = arms_name(side, environment);
                    let names: Vec<&str> = worn_arms.iter().map(String::as_str).collect();
                    match compose(&name, &names, &parts.arms, &arms_hierarchy, &mut arms_check) {
                        Ok(skel) => {
                            report.push(format!(
                                "codol characters: {name} = {}",
                                worn_arms.join(" + ")
                            ));
                            let keys = keys_of(&skel, materials);
                            built_arms.push(Arms {
                                name: name.clone(),
                                skel,
                                keys,
                            });
                            Some(name)
                        }
                        Err(error) => {
                            report.push(format!("codol characters: {error}"));
                            None
                        }
                    }
                });
            // The side's own kit wears the assault rig; each class swaps in
            // its sibling rig when the packs have it.
            let rig = chosen
                .iter()
                .position(|part| part.starts_with("bar_") && part.contains(RIG));
            let mut variants = vec![(None, character_name(side, environment), chosen.clone())];
            for (word, class) in CLASS_RIGS {
                let Some(at) = rig else { break };
                let swapped = chosen[at].replacen(RIG, word, 1);
                if !parts.parts.contains_key(&swapped) {
                    continue;
                }
                let mut worn = chosen.clone();
                worn[at] = swapped;
                variants.push((
                    Some(class),
                    format!("{}_{word}", character_name(side, environment)),
                    worn,
                ));
            }
            for (class, name, worn) in variants {
                let names: Vec<&str> = worn.iter().map(String::as_str).collect();
                match compose(&name, &names, &parts.parts, &hierarchy, &mut check) {
                    Ok(skel) => {
                        let keys = keys_of(&skel, materials);
                        if class.is_none() {
                            report.push(format!(
                                "codol characters: {name} = {} ({} bones)",
                                worn.join(" + "),
                                skel.bones.len(),
                            ));
                        }
                        out.push(Character {
                            name,
                            axis,
                            environment,
                            class,
                            arms: arms.clone(),
                            skel,
                            keys,
                        });
                    }
                    Err(error) => report.push(format!("codol characters: {error}")),
                }
            }
        }
    }
    report.push(format!(
        "codol characters: {} parts, {} arm parts ({} failed), {} characters, {} arms; body pose check: rotation {:.4} rad, translation {:.3} (arms differ from bind by {:.1})",
        parts.parts.len(),
        parts.arms.len(),
        parts.failed.len(),
        out.len(),
        built_arms.len(),
        check.rotation,
        check.translation,
        arms_check.translation
    ));
    Built {
        characters: out,
        arms: built_arms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_third_person_slot_models() {
        assert!(is_part_model("hea_eve_ss_f_yel_00"));
        assert!(is_part_model(",fja_bdurolled_tf_m_wht_00"));
        assert!(!is_part_model("fja_bdurolled_tf_m_vmchar_wht_10"));
        assert!(!is_part_model("wea_ak47_ak47_vmgun"));
        assert!(is_arms_part("fja_bdurolled_tf_m_vmchar_wht_10"));
        assert!(is_arms_part("han_tactical_ss_s_vmchar_12"));
        assert!(!is_arms_part("hea_eve_ss_f_yel_00"));
        assert!(asset_model::is_arms_model(&arms_name("tf", "woo")));
    }

    #[test]
    fn characters_are_wearable_bodies_with_labels() {
        let name = character_name("sc", "woo");
        assert!(asset_model::is_wearable_body(&name));
        assert!(asset_model::body_has_own_head(&name));
        assert_eq!(
            character_label(&name).as_deref(),
            Some("SHADOW COMPANY (WOODLAND)")
        );
        assert_eq!(character_label("mp_body_us_army_assault_a"), None);
        assert_eq!(
            character_label(&format!("{name}_lmg")).as_deref(),
            Some("SHADOW COMPANY (WOODLAND, LMG)")
        );
    }

    #[test]
    fn maps_pick_an_environment() {
        assert_eq!(map_environment("mp_crash_tropical"), "woo");
        assert_eq!(map_environment("mp_afghan"), "des");
        assert_eq!(map_environment("mp_rust_long"), "urb");
    }
}
