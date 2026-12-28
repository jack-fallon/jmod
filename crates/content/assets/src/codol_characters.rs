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

/// The two sides' names, badges and colors: every CoD Online match is Task
/// Force against Shadow Company, whichever map it is on. The names go into
/// `strings`, where the scoreboard and the match screens look them up.
pub fn team_settings(strings: &mut crate::LocalizeCatalog) -> crate::MapTeamSettings {
    use asset_core::{AssetKey, AssetKind, AssetNamespace::Codol};
    let mut side = |key: &str, name: &str, badge: &str| {
        strings.ingest(Codol, key, name.as_bytes());
        (
            AssetKey::new(Codol, AssetKind::Localize, key).ok(),
            AssetKey::new(Codol, AssetKind::Material, badge).ok(),
        )
    };
    let (allies_name, allies) = side("CODOL_TASK_FORCE", "Task Force", "faction_128_taskforce141");
    let (axis_name, axis) = side("CODOL_SHADOW_COMPANY", "Shadow Company", "faction_128_arab");
    crate::MapTeamSettings {
        allies_color: Some([0.12, 0.26, 0.42]),
        axis_color: Some([0.42, 0.10, 0.10]),
        allies_name,
        axis_name,
        allies,
        axis,
        ..Default::default()
    }
}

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

/// The first-person arms' name: `viewhands_` makes them arms.
pub fn arms_name(side: &str, environment: &str) -> String {
    format!("viewhands_codol_{side}_m_{environment}")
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
    if rest.starts_with("look_") {
        return Some("MY LOOK".to_owned());
    }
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

/// A row of a part table: the item, who may wear it, and its models.
#[derive(Clone, Debug)]
struct Row {
    item: String,
    gender: String,
    side: String,
    environment: String,
    model: String,
    /// The first-person model (sleeves and gloves only).
    view: String,
}

impl Row {
    /// Whether a man (`m`) or woman (`f`) of `side` may wear it, on
    /// `environment` when given.
    fn fits(&self, gender: &str, side: &str, environment: Option<&str>) -> bool {
        (self.gender == gender || self.gender == "s")
            && (self.side == side || self.side == "ss")
            && environment.is_none_or(|env| self.environment == env || self.environment == "sss")
    }
}

/// The slots a look may leave empty, and the choice that does.
pub const OPTIONAL: [&str; 4] = ["heg", "ves", "eye", "bar"];
pub const NONE: &str = "none";

/// The slot of a look that says who wears it, and the choice for a woman
/// (a look without one is a man's).
pub const GENDER: &str = "gen";
pub const WOMAN: &str = "gen_f";

/// `f` when `items` choose a woman, else `m`.
fn gender_of(items: &[String]) -> &'static str {
    if items.iter().any(|item| item == WOMAN) {
        "f"
    } else {
        "m"
    }
}

/// Everything a character can be put together from: the part tables and
/// the captured parts, kept so a player's own look can be built on any map.
pub(crate) struct Wardrobe {
    rows: HashMap<String, Vec<Row>>,
    parts: HashMap<String, ModelSkel>,
    arms: HashMap<String, ModelSkel>,
    hierarchy: Hierarchy,
    arms_hierarchy: Hierarchy,
    /// The material of each material index the parts' surfaces use.
    keys: HashMap<usize, crate::MaterialKey>,
}

impl Wardrobe {
    fn new(
        parts: PartCapture,
        tables: &[crate::CapturedStringTable],
        materials: &crate::MaterialCatalog,
    ) -> Self {
        let mut rows = HashMap::new();
        for slot in SLOTS {
            let Some(table) = tables.iter().find(|t| {
                t.name
                    .eq_ignore_ascii_case(&format!("mp/cocharitems/{slot}.csv"))
            }) else {
                continue;
            };
            let list: Vec<Row> = (0..table.rows as i32)
                .filter_map(|row| {
                    let mut tags = table.cell(row, 2).split_whitespace();
                    Some(Row {
                        item: table.cell(row, 0).to_owned(),
                        gender: tags.next()?.to_owned(),
                        side: tags.next()?.to_owned(),
                        environment: tags.next()?.to_owned(),
                        model: table.cell(row, 3).trim_start_matches(',').to_owned(),
                        view: table.cell(row, 4).trim_start_matches(',').to_owned(),
                    })
                })
                .filter(|row| parts.parts.contains_key(&row.model))
                .collect();
            rows.insert(slot.to_owned(), list);
        }
        let mut keys = HashMap::new();
        for skel in parts.parts.values().chain(parts.arms.values()) {
            for local in skel.surface_materials.iter().flatten() {
                let index = local.get();
                if let Some(row) = materials.materials.get(index) {
                    keys.entry(index).or_insert_with(|| crate::MaterialKey {
                        namespace: row.namespace,
                        name: row.name.as_str().to_owned(),
                    });
                }
            }
        }
        Self {
            hierarchy: Hierarchy::new(&parts.parts),
            arms_hierarchy: Hierarchy::new(&parts.arms),
            rows,
            parts: parts.parts,
            arms: parts.arms,
            keys,
        }
    }

    fn rows(&self, slot: &str) -> &[Row] {
        self.rows.get(slot).map_or(&[], Vec::as_slice)
    }

    /// The items a man or woman of `side` may choose for `slot`, in the
    /// table's order (zombie items left out).
    pub fn items(&self, slot: &str, side: &str, gender: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for row in self.rows(slot) {
            if row.fits(gender, side, None)
                && !row.item.starts_with(&format!("{slot}_zm"))
                && !out.contains(&row.item)
            {
                out.push(row.item.clone());
            }
        }
        out
    }

    /// The row worn in `slot`: the chosen item (for the environment, or any
    /// it has), else the first that fits, `prefer` first.
    fn part(
        &self,
        slot: &str,
        (gender, side): (&str, &str),
        environment: &str,
        choice: Option<&str>,
        prefer: &dyn Fn(&Row) -> bool,
    ) -> Option<&Row> {
        let fitting = || {
            self.rows(slot)
                .iter()
                .filter(|row| row.fits(gender, side, Some(environment)))
        };
        if let Some(item) = choice {
            if let Some(row) = fitting().find(|row| row.item == item).or_else(|| {
                self.rows(slot)
                    .iter()
                    .find(|row| row.item == item && row.fits(gender, side, None))
            }) {
                return Some(row);
            }
        }
        fitting()
            .find(|row| prefer(row))
            .or_else(|| fitting().next())
    }

    /// The parts a soldier of `side` wears on `environment`, with `choices`
    /// ([`WOMAN`], items, or `<slot>_none` to leave an optional slot empty) over the
    /// first that fit. The rig follows the vest's family, an assault one.
    fn outfit(&self, side: &str, environment: &str, choices: &[String]) -> Vec<&Row> {
        let who = (gender_of(choices), side);
        let chosen = |slot: &str| {
            choices
                .iter()
                .find(|choice| choice.split_once('_').is_some_and(|(s, _)| s == slot))
                .map(String::as_str)
        };
        let mut out: Vec<&Row> = Vec::new();
        let mut slots: Vec<&str> = WORN.to_vec();
        if chosen("eye").is_some() {
            slots.push("eye");
        }
        for slot in slots {
            let choice = chosen(slot);
            if choice == Some(&format!("{slot}_{NONE}")) {
                continue;
            }
            let vest = out
                .iter()
                .find(|row| row.item.starts_with("ves_"))
                .map(|row| row.item[4..].to_owned());
            if slot == "bar" && vest.is_none() && chosen("ves").is_some() {
                // No vest, no rig over it.
                continue;
            }
            let prefer = |row: &Row| {
                slot == "bar"
                    && row.item.contains(RIG)
                    && vest
                        .as_deref()
                        .is_none_or(|family| row.item.contains(family))
            };
            if let Some(row) = self.part(slot, who, environment, choice, &prefer) {
                out.push(row);
            }
        }
        // A rig of the vest's own family, else any assault rig.
        if !out.iter().any(|row| row.item.starts_with("bar_"))
            && chosen("bar").is_none()
            && out.iter().any(|row| row.item.starts_with("ves_"))
            && let Some(row) =
                self.part("bar", who, environment, None, &|row| row.item.contains(RIG))
        {
            out.push(row);
        }
        out
    }

    /// The first-person parts for `worn`: the jacket's sleeves, then the
    /// gloves'.
    fn arms_of(&self, worn: &[&Row]) -> Vec<String> {
        ["fja_", "han_"]
            .iter()
            .filter_map(|prefix| {
                let row = worn.iter().find(|row| row.item.starts_with(prefix))?;
                self.arms.contains_key(&row.view).then(|| row.view.clone())
            })
            .collect()
    }

    fn keys(&self, skel: &ModelSkel) -> Vec<Option<crate::MaterialKey>> {
        skel.surface_materials
            .iter()
            .map(|local| self.keys.get(&local.as_ref()?.get()).cloned())
            .collect()
    }

    /// The material names the parts in `models` use.
    fn material_names(&self, models: &[String]) -> std::collections::HashSet<String> {
        models
            .iter()
            .filter_map(|model| self.parts.get(model).or_else(|| self.arms.get(model)))
            .flat_map(|skel| self.keys(skel))
            .flatten()
            .map(|key| key.name)
            .collect()
    }

    /// Every material name any part uses.
    pub(crate) fn all_material_names(&self) -> std::collections::HashSet<String> {
        self.keys.values().map(|key| key.name.clone()).collect()
    }

    /// A body named `name` from `rows`' parts, with its material keys.
    fn body(
        &self,
        name: &str,
        rows: &[&Row],
        check: &mut ComposeCheck,
    ) -> Result<(ModelSkel, Vec<Option<crate::MaterialKey>>), String> {
        let names: Vec<&str> = rows.iter().map(|row| row.model.as_str()).collect();
        let skel = compose(name, &names, &self.parts, &self.hierarchy, check)?;
        let keys = self.keys(&skel);
        Ok((skel, keys))
    }

    /// First-person arms named `name` for `rows`, when the jacket has
    /// sleeves.
    fn arms_for(
        &self,
        name: &str,
        rows: &[&Row],
        check: &mut ComposeCheck,
    ) -> Option<Result<(ModelSkel, Vec<Option<crate::MaterialKey>>), String>> {
        let worn = self.arms_of(rows);
        worn.first().filter(|part| part.starts_with("fja_"))?;
        let names: Vec<&str> = worn.iter().map(String::as_str).collect();
        Some(
            compose(name, &names, &self.arms, &self.arms_hierarchy, check).map(|skel| {
                let keys = self.keys(&skel);
                (skel, keys)
            }),
        )
    }
}

/// The wardrobe the menu lists, once a walk has read it.
static MENU_WARDROBE: std::sync::Mutex<Option<Arc<Wardrobe>>> = std::sync::Mutex::new(None);

/// Whether the Character screen can list the wardrobe; the first call
/// starts reading CoD Online's common zones on a worker.
pub fn menu_wardrobe_ready() -> bool {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if MENU_WARDROBE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
    {
        return true;
    }
    if !STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        std::thread::Builder::new()
            .name("codol wardrobe".into())
            .spawn(crate::lane::iw4::codol_prewarm_donor)
            .map_err(|error| diag::warn!(World, "codol wardrobe: no thread — {error}"))
            .ok();
    }
    false
}

/// The materials the wardrobe's parts use, with their images, for the
/// Character screen's preview.
static MENU_MATERIALS: std::sync::Mutex<Option<Arc<crate::MaterialCatalog>>> =
    std::sync::Mutex::new(None);

pub(crate) fn set_menu_materials(materials: Arc<crate::MaterialCatalog>) {
    *MENU_MATERIALS.lock().unwrap_or_else(|e| e.into_inner()) = Some(materials);
}

/// The environment the Character screen shows looks in.
pub const PREVIEW_ENVIRONMENT: &str = "urb";

/// The body of the look `key` (`codol:tf:...`), as a map in
/// [`PREVIEW_ENVIRONMENT`] would build it, with its material keys and the
/// materials they name. Waits (up to two minutes) for the menu's read of
/// the wardrobe, starting it if need be.
pub(crate) fn look_preview_body(
    key: &str,
) -> Result<
    (
        ModelSkel,
        Vec<Option<crate::MaterialKey>>,
        Arc<crate::MaterialCatalog>,
    ),
    String,
> {
    let look = Look::parse(key).ok_or("not a CoD Online look")?;
    let started = std::time::Instant::now();
    let (wardrobe, materials) = loop {
        if menu_wardrobe_ready() {
            let wardrobe = MENU_WARDROBE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let materials = MENU_MATERIALS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let (Some(wardrobe), Some(materials)) = (wardrobe, materials) {
                break (wardrobe, materials);
            }
        }
        if started.elapsed() > std::time::Duration::from_secs(120) {
            return Err("CoD Online's wardrobe was not read".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let rows = wardrobe.outfit(&look.side, PREVIEW_ENVIRONMENT, &look.items);
    let mut check = ComposeCheck::default();
    let (skel, keys) = wardrobe.body("codol_look_preview", &rows, &mut check)?;
    Ok((skel, keys, materials))
}

/// The items `look`'s wearer may choose for `slot`, once CoD Online's parts
/// have been read; `None` before.
pub fn menu_items(slot: &str, look: &Look) -> Option<Vec<String>> {
    let wardrobe = MENU_WARDROBE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    Some(wardrobe.items(slot, &look.side, gender_of(&look.items)))
}

/// The slots the Character screen offers, in its order, with their names.
pub const LOOK_SLOTS: [(&str, &str); 9] = [
    ("hea", "HEAD"),
    ("heg", "HEADGEAR"),
    ("eye", "EYEWEAR"),
    ("fja", "JACKET"),
    ("ves", "VEST"),
    ("bar", "RIG"),
    ("han", "GLOVES"),
    ("fpa", "TROUSERS"),
    ("boo", "BOOTS"),
];

/// An item's name as the menu shows it: `fja_bdurolled` → `BDUROLLED`.
pub fn item_caption(item: &str) -> String {
    let rest = item.split_once('_').map_or(item, |(_, rest)| rest);
    if rest == NONE {
        return "NONE".to_owned();
    }
    rest.replace('_', " ").to_ascii_uppercase()
}

/// A player's own look: a side (`tf`, `sc`) and the items chosen over its
/// defaults, as the outfit key `codol:<side>:<item>,<item>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub side: String,
    pub items: Vec<String>,
}

impl Look {
    pub fn parse(key: &str) -> Option<Self> {
        let rest = key.strip_prefix("codol:")?;
        let (side, items) = rest.split_once(':').unwrap_or((rest, ""));
        matches!(side, "tf" | "sc").then(|| Self {
            side: side.to_owned(),
            items: items
                .split(',')
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    }

    pub fn key(&self) -> String {
        format!("codol:{}:{}", self.side, self.items.join(","))
    }

    /// The item chosen for `slot`, if any.
    pub fn item(&self, slot: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.split_once('_').is_some_and(|(s, _)| s == slot))
            .map(String::as_str)
    }

    /// Whether a woman wears it.
    pub fn is_woman(&self) -> bool {
        gender_of(&self.items) == "f"
    }

    /// This look on a woman or a man, keeping the choices `can_wear` allows
    /// (slot, item) once changed.
    pub fn worn_by(&self, woman: bool, can_wear: impl Fn(&Self, &str, &str) -> bool) -> Self {
        let mut out = self.with(GENDER, woman.then_some(WOMAN));
        let bare = out.clone();
        out.items.retain(|item| {
            let slot = item.split_once('_').map_or("", |(slot, _)| slot);
            slot == GENDER || item.ends_with(&format!("_{NONE}")) || can_wear(&bare, slot, item)
        });
        out
    }

    /// This look with `item` in `slot` (`None` back to the default).
    pub fn with(&self, slot: &str, item: Option<&str>) -> Self {
        let mut out = self.clone();
        out.items
            .retain(|chosen| chosen.split_once('_').is_none_or(|(s, _)| s != slot));
        if let Some(item) = item {
            out.items.push(item.to_owned());
            out.items.sort_by_key(|item| {
                LOOK_SLOTS
                    .iter()
                    .position(|(slot, _)| item.starts_with(&format!("{slot}_")))
            });
        }
        out
    }
}

/// Looks seen this run (newest first), by outfit ID: the loader builds them.
static LOOKS: std::sync::Mutex<Vec<(u32, Look)>> = std::sync::Mutex::new(Vec::new());
/// The local player's looks for Allies, Axis and free-for-all, and whether
/// the match they are in, or about to be, is free-for-all (`None` when not
/// known yet).
static LOCAL_LOOKS: std::sync::Mutex<([Option<u32>; 3], Option<bool>)> =
    std::sync::Mutex::new(([None; 3], None));
/// The most looks one map builds.
const MAX_LOOKS: usize = 12;

/// Makes `key` a look the host accepts and the next load builds; its outfit
/// ID, or `None` when it is not a CoD Online look.
pub fn register_look(key: &str) -> Option<u32> {
    let look = Look::parse(key)?;
    let id = outfits::key_id(key)?;
    let faction = if look.side == "sc" {
        outfits::Faction::Axis
    } else {
        outfits::Faction::Allies
    };
    outfits::permit_extra(id, faction);
    let mut looks = LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    if looks.first().is_none_or(|(first, _)| *first != id) {
        looks.retain(|(seen, _)| *seen != id);
        looks.insert(0, (id, look));
        looks.truncate(MAX_LOOKS);
    }
    Some(id)
}

/// The looks this player wears on Allies, on Axis and in free-for-all
/// (`free_for_all`: whether the match under way or up next is one).
pub fn set_local_looks(picks: [Option<u32>; 3], free_for_all: Option<bool>) {
    *LOCAL_LOOKS.lock().unwrap_or_else(|e| e.into_inner()) = (picks, free_for_all);
}

/// Every look this player may show in the match under way.
pub(crate) fn local_picks() -> [Option<u32>; 3] {
    LOCAL_LOOKS.lock().unwrap_or_else(|e| e.into_inner()).0
}

/// The wardrobe and its materials, once read.
pub(crate) fn read_wardrobe() -> Option<(Arc<Wardrobe>, Arc<crate::MaterialCatalog>)> {
    let wardrobe = MENU_WARDROBE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    let materials = MENU_MATERIALS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    Some((wardrobe, materials))
}

pub(crate) fn looks() -> Vec<(u32, Look)> {
    LOOKS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A built look's body and arms names.
pub fn look_body_name(id: u32) -> String {
    format!("mp_body_complete_codol_look_{id:08x}")
}

/// The environment in a character's name ([`character_name`]).
pub(crate) fn environment_of(name: &str) -> Option<&'static str> {
    let rest = name.strip_prefix("mp_body_complete_codol_")?;
    let tag = rest.split('_').nth(2)?;
    ENVIRONMENTS.into_iter().find(|known| *known == tag)
}

pub(crate) fn look_arms_name(id: u32) -> String {
    format!("viewhands_codol_look_{id:08x}")
}

/// A model with its material keys, ready to bind to a map's catalog.
pub(crate) type Keyed = (ModelSkel, Vec<Option<crate::MaterialKey>>);

/// The looks registered so far, built for `environment`: (outfit ID,
/// side is axis, body, arms).
pub(crate) fn build_looks(
    wardrobe: &Wardrobe,
    environment: &str,
    report: &mut Vec<String>,
) -> Vec<(u32, bool, Keyed, Option<Keyed>)> {
    build_these(wardrobe, environment, &looks(), report)
}

/// [`build_looks`] for `wanted` alone.
pub(crate) fn build_these(
    wardrobe: &Wardrobe,
    environment: &str,
    wanted: &[(u32, Look)],
    report: &mut Vec<String>,
) -> Vec<(u32, bool, Keyed, Option<Keyed>)> {
    let mut check = ComposeCheck::default();
    let mut out = Vec::new();
    for (id, look) in wanted {
        let id = *id;
        let rows = wardrobe.outfit(&look.side, environment, &look.items);
        let body = match wardrobe.body(&look_body_name(id), &rows, &mut check) {
            Ok(body) => body,
            Err(error) => {
                report.push(format!("codol looks: {error}"));
                continue;
            }
        };
        let arms = wardrobe
            .arms_for(&look_arms_name(id), &rows, &mut check)
            .and_then(Result::ok);
        report.push(format!(
            "codol looks: {} = {}",
            look.key(),
            rows.iter()
                .map(|row| row.model.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        ));
        out.push((id, look.side == "sc", body, arms));
    }
    out
}

/// The materials the registered looks would use on `environment`.
pub(crate) fn look_material_names(
    wardrobe: &Wardrobe,
    environment: &str,
) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    for (_, look) in looks() {
        let rows = wardrobe.outfit(&look.side, environment, &look.items);
        let mut models: Vec<String> = rows.iter().map(|row| row.model.clone()).collect();
        models.extend(wardrobe.arms_of(&rows));
        names.extend(wardrobe.material_names(&models));
    }
    names
}

/// The look whose arms the local player's first person wears on each side
/// (`[allies, axis]`): free-for-all's on both in such a match, the side's
/// own in a team match, and before the kind of match is known the side's or
/// free-for-all's.
pub(crate) fn local_looks() -> [Option<u32>; 2] {
    let (picks, free_for_all) = *LOCAL_LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    match free_for_all {
        Some(true) => [picks[2]; 2],
        Some(false) => [picks[0], picks[1]],
        None => [picks[0].or(picks[2]), picks[1].or(picks[2])],
    }
}

/// What [`build`] makes.
pub(crate) struct Built {
    pub characters: Vec<Character>,
    pub arms: Vec<Arms>,
    pub wardrobe: Option<Arc<Wardrobe>>,
}

impl Default for Built {
    fn default() -> Self {
        Self {
            characters: Vec::new(),
            arms: Vec::new(),
            wardrobe: None,
        }
    }
}

/// Every side's character for every environment, merged from `parts` by
/// the `mp/cocharitems/` tables, and the wardrobe they came from.
pub(crate) fn build(
    parts: PartCapture,
    tables: &[crate::CapturedStringTable],
    materials: &crate::MaterialCatalog,
    report: &mut Vec<String>,
) -> Built {
    let (part_count, arm_count, failed) = (parts.parts.len(), parts.arms.len(), parts.failed.len());
    let wardrobe = Arc::new(Wardrobe::new(parts, tables, materials));
    *MENU_WARDROBE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&wardrobe));
    let mut built_arms = Vec::new();
    // The arms' tags sit away from their bind pose, so they keep their
    // stored poses and are checked apart from the bodies.
    let mut arms_check = ComposeCheck::default();
    let mut out = Vec::new();
    let mut check = ComposeCheck::default();
    for environment in ENVIRONMENTS {
        for (side, axis) in SIDES {
            let rows = wardrobe.outfit(side, environment, &[]);
            let arms =
                match wardrobe.arms_for(&arms_name(side, environment), &rows, &mut arms_check) {
                    Some(Ok((skel, keys))) => {
                        let name = arms_name(side, environment);
                        report.push(format!(
                            "codol characters: {name} = {}",
                            wardrobe.arms_of(&rows).join(" + ")
                        ));
                        built_arms.push(Arms {
                            name: name.clone(),
                            skel,
                            keys,
                        });
                        Some(name)
                    }
                    Some(Err(error)) => {
                        report.push(format!("codol characters: {error}"));
                        None
                    }
                    None => None,
                };
            // The side's own kit wears the assault rig; each class swaps in
            // its sibling rig when the packs have it.
            let rig = rows
                .iter()
                .position(|row| row.item.starts_with("bar_") && row.model.contains(RIG));
            let mut variants: Vec<(Option<asset_model::KitClass>, String, Vec<&Row>)> =
                vec![(None, character_name(side, environment), rows.clone())];
            let swaps: Vec<(asset_model::KitClass, &str, Row)> = CLASS_RIGS
                .iter()
                .filter_map(|(word, class)| {
                    let at = rig?;
                    let model = rows[at].model.replacen(RIG, word, 1);
                    if wardrobe.parts.contains_key(&model) {
                        let mut row = rows[at].clone();
                        row.model = model;
                        return Some((*class, *word, row));
                    }
                    // A vest family without this class's rig: the base one.
                    let base = wardrobe.part("bar", ("m", side), environment, None, &|row| {
                        row.item.contains(word) && row.item.starts_with("bar_base")
                    })?;
                    base.item
                        .contains(word)
                        .then(|| (*class, *word, base.clone()))
                })
                .collect();
            for (class, word, row) in &swaps {
                let mut worn = rows.clone();
                worn[rig.unwrap_or_default()] = row;
                variants.push((
                    Some(*class),
                    format!("{}_{word}", character_name(side, environment)),
                    worn,
                ));
            }
            for (class, name, worn) in variants {
                match wardrobe.body(&name, &worn, &mut check) {
                    Ok((skel, keys)) => {
                        if class.is_none() {
                            report.push(format!(
                                "codol characters: {name} = {} ({} bones)",
                                worn.iter()
                                    .map(|row| row.model.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" + "),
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
        "codol characters: {part_count} parts, {arm_count} arm parts ({failed} failed), {} characters, {} arms; body pose check: rotation {:.4} rad, translation {:.3} (arms differ from bind by {:.1})",
        out.len(),
        built_arms.len(),
        check.rotation,
        check.translation,
        arms_check.translation
    ));
    Built {
        characters: out,
        arms: built_arms,
        wardrobe: Some(wardrobe),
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
        assert_eq!(environment_of(&name), Some("woo"));
        assert_eq!(environment_of(&look_body_name(7)), None);
        assert_eq!(
            character_label(&format!("{name}_lmg")).as_deref(),
            Some("SHADOW COMPANY (WOODLAND, LMG)")
        );
    }

    #[test]
    fn looks_round_trip_as_outfit_keys() {
        let look = Look::parse("codol:tf:")
            .unwrap()
            .with("fja", Some("fja_ghost"))
            .with("hea", Some("hea_socomb"));
        assert_eq!(look.key(), "codol:tf:hea_socomb,fja_ghost");
        assert_eq!(Look::parse(&look.key()), Some(look.clone()));
        assert_eq!(look.item("fja"), Some("fja_ghost"));
        assert_eq!(look.with("fja", None).item("fja"), None);
        assert!(Look::parse("codol:zm:fja_x").is_none());
        // A woman's look keeps what she can wear, and leads its key.
        let hers = look
            .with("heg", Some("heg_none"))
            .worn_by(true, |_, _, item| item == "fja_ghost");
        assert_eq!(hers.key(), "codol:tf:gen_f,heg_none,fja_ghost");
        assert_eq!(Look::parse(&hers.key()), Some(hers.clone()));
        assert!(hers.is_woman() && !look.is_woman());
        assert_eq!(
            hers.worn_by(false, |_, _, _| true).key(),
            "codol:tf:heg_none,fja_ghost"
        );
        let id = register_look(&look.key()).unwrap();
        assert!(outfits::is_known(id));
        assert!(outfits::host_permits(id, true, false));
        assert!(!outfits::host_permits(id, true, true));
        assert_eq!(
            character_label(&look_body_name(id)).as_deref(),
            Some("MY LOOK")
        );
    }

    #[test]
    fn items_fit_their_wearer() {
        let row = |gender: &str, side: &str, environment: &str| Row {
            item: String::new(),
            gender: gender.into(),
            side: side.into(),
            environment: environment.into(),
            model: String::new(),
            view: String::new(),
        };
        assert!(row("f", "tf", "sss").fits("f", "tf", Some("urb")));
        assert!(!row("f", "tf", "sss").fits("m", "tf", Some("urb")));
        assert!(!row("m", "ss", "sss").fits("f", "tf", None));
        assert!(row("s", "ss", "des").fits("f", "sc", None));
        assert!(!row("s", "ss", "des").fits("f", "sc", Some("urb")));
    }

    #[test]
    fn maps_pick_an_environment() {
        assert_eq!(map_environment("mp_crash_tropical"), "woo");
        assert_eq!(map_environment("mp_afghan"), "des");
        assert_eq!(map_environment("mp_rust_long"), "urb");
    }
}
