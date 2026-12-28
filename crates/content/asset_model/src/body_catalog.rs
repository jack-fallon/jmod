use std::collections::HashMap;

use fastfile_iw4::{ScriptStrings, ZoneStream};

use crate::asset_graph::{
    AssetEdge, AssetEdgeCensus, capture_xmodel_material_slots, stamp_xmodel_material_edges,
};
use crate::model_skel::{
    ModelSkel, capture_body_skel, capture_body_skel_iw5, capture_body_skel_t5,
};
use crate::soldiers::{
    KitClass, SoldierKit, SoldierKits, body_has_own_head, body_has_tp_attach_bones, head_for_body,
    is_body_model, is_soldier_head, is_wearable_body, soldier_kits,
};
use asset_material::{MaterialCatalog, MaterialDefinitions};

pub const BODY_SPINE_BONES: &[&str] = &[
    "torso_stabilizer",
    "pelvis",
    "j_spinelower",
    "j_spineupper",
    "j_spine4",
    "j_head",
];

#[derive(Clone, Debug)]
pub struct BodyMeshEntry {
    pub skel: ModelSkel,

    pub material_keys: Vec<Option<asset_core::MaterialKey>>,

    pub material_edges: Vec<AssetEdge<crate::MaterialSpace>>,
}

impl BodyMeshEntry {
    fn from_skel(skel: ModelSkel, materials: Option<&MaterialCatalog>) -> Self {
        let (material_keys, material_edges) =
            capture_xmodel_material_slots(&skel.surface_materials, materials.map(|c| &**c));
        Self {
            skel,
            material_keys,
            material_edges,
        }
    }

    /// An entry whose surfaces name their materials directly.
    pub fn keyed(
        skel: ModelSkel,
        material_keys: Vec<Option<asset_core::MaterialKey>>,
        materials: &MaterialDefinitions,
    ) -> Self {
        let mut entry = Self {
            skel,
            material_keys,
            material_edges: Vec::new(),
        };
        entry.resolve_materials(materials);
        entry
    }

    pub(crate) fn resolve_materials(&mut self, materials: &MaterialDefinitions) {
        stamp_xmodel_material_edges(
            &mut self.material_keys,
            &mut self.material_edges,
            &self.skel.surface_materials,
            materials,
        );
    }

    pub fn material_present_name(&self, surface: usize) -> Option<&str> {
        self.material_edges
            .get(surface)?
            .is_bound()
            .then(|| Some(self.material_keys.get(surface)?.as_ref()?.name.as_str()))
            .flatten()
    }

    pub fn bone_count(&self) -> usize {
        self.skel.bones.len()
    }

    pub fn has_spine_chain(&self) -> bool {
        BODY_SPINE_BONES
            .iter()
            .all(|want| self.skel.bone_names.iter().any(|n| n == want))
    }

    pub fn bone_names(&self) -> &[String] {
        &self.skel.bone_names
    }
}

/// Bind-pose bodies shorter than this are not worn. Every real soldier
/// measures 60 units or more (MW2 to Black Ops); a body far shorter is a
/// cut built at another scale (Black Ops' Shangri-La `_m` zombies measure
/// 30) and stands knee-high in a match.
pub const MIN_WEARABLE_BODY_HEIGHT: f32 = 45.0;

/// The bind-pose height of a body's mesh, None with no vertices.
pub fn body_height(entry: &BodyMeshEntry) -> Option<f32> {
    let mut z = entry.skel.positions.iter().map(|p| p[2]);
    let first = z.next()?;
    let (lo, hi) = z.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
    Some(hi - lo)
}

/// True for a body too short to wear ([`MIN_WEARABLE_BODY_HEIGHT`]).
pub fn is_miniature(entry: &BodyMeshEntry) -> bool {
    body_height(entry).is_some_and(|height| height < MIN_WEARABLE_BODY_HEIGHT)
}

#[derive(Clone, Debug, Default)]
pub struct BodyMeshCatalog {
    entries: HashMap<String, BodyMeshEntry>,
    /// Soldiers borrowed from other maps for Sandbox skins: wearable, never
    /// a team's kit.
    extra: std::collections::HashSet<String>,
    kits_cache: std::sync::OnceLock<SoldierKits>,
    team_kits: Option<SoldierKits>,
    class_kits: HashMap<(bool, KitClass), SoldierKit>,
    /// Kits for outfits the map built itself (CoD Online's looks), by
    /// outfit ID.
    outfit_kits: HashMap<u32, SoldierKit>,
    /// The kit whose arms this player's first person wears on each side
    /// (`[allies, axis]`), when it is not the team's.
    hands_kits: [Option<SoldierKit>; 2],
}

#[derive(Clone, Debug, Default)]
pub struct BodyMeshBuild {
    catalog: BodyMeshCatalog,
    strings: ScriptStrings,
}

impl std::ops::Deref for BodyMeshBuild {
    type Target = BodyMeshCatalog;

    fn deref(&self) -> &Self::Target {
        &self.catalog
    }
}

impl BodyMeshBuild {
    /// `catalog` open to additions again (a look put on during a match).
    pub fn reopen(catalog: BodyMeshCatalog) -> Self {
        Self {
            catalog,
            ..Self::default()
        }
    }

    pub fn publish(self) -> BodyMeshCatalog {
        self.catalog
    }

    pub fn set_strings(&mut self, strings: ScriptStrings) {
        self.strings = strings;
    }

    pub fn capture(&mut self, stream: &ZoneStream<'_>, materials: &MaterialCatalog) {
        let Some(geometry) = stream.xmodel() else {
            return;
        };
        let Some(skel) = capture_body_skel(stream, &self.strings, geometry, Some(materials)) else {
            return;
        };
        self.insert_entry(
            skel.name.clone(),
            BodyMeshEntry::from_skel(skel, Some(materials)),
        );
    }

    pub fn capture_t5(
        &mut self,
        stream: &fastfile_t5::ZoneStream<'_>,
        strings: &fastfile_t5::ScriptStrings,
        materials: &MaterialCatalog,
    ) {
        let Some(geometry) = stream.latest_xmodel() else {
            return;
        };
        let Some(skel) = capture_body_skel_t5(stream, strings, geometry, Some(materials)) else {
            return;
        };
        self.insert_entry(
            skel.name.clone(),
            BodyMeshEntry::from_skel(skel, Some(materials)),
        );
    }

    pub fn capture_iw5(
        &mut self,
        stream: &fastfile_iw5::ZoneStream<'_>,
        strings: &fastfile_iw5::ScriptStrings,
        materials: &MaterialCatalog,
    ) {
        let Some(geometry) = stream.latest_xmodel() else {
            return;
        };
        let Some(skel) = capture_body_skel_iw5(stream, strings, geometry, Some(materials)) else {
            return;
        };
        self.insert_entry(
            skel.name.clone(),
            BodyMeshEntry::from_skel(skel, Some(materials)),
        );
    }

    fn insert_entry(&mut self, name: String, entry: BodyMeshEntry) {
        self.catalog.kits_cache = std::sync::OnceLock::new();
        self.catalog.entries.entry(name).or_insert(entry);
    }

    /// Takes out the entries `keep` wants (a donor zone's walk).
    pub fn take_where(&mut self, keep: impl Fn(&str) -> bool) -> Vec<(String, BodyMeshEntry)> {
        let names: Vec<String> = self
            .catalog
            .entries
            .keys()
            .filter(|name| keep(name))
            .cloned()
            .collect();
        names
            .into_iter()
            .filter_map(|name| {
                self.catalog
                    .entries
                    .remove(&name)
                    .map(|entry| (name, entry))
            })
            .collect()
    }

    /// Adds soldiers from another map: wearable as Sandbox skins, but kept
    /// out of the team kits. A model this map has already stays this map's.
    pub fn insert_extra(&mut self, name: String, entry: BodyMeshEntry) {
        if self.catalog.entries.contains_key(&name) {
            return;
        }
        self.catalog.extra.insert(name.clone());
        self.insert_entry(name, entry);
    }

    pub fn insert(&mut self, skel: crate::ModelSkel) {
        self.insert_captured(skel, None);
    }

    pub fn insert_captured(&mut self, skel: crate::ModelSkel, materials: Option<&MaterialCatalog>) {
        self.insert_entry(skel.name.clone(), BodyMeshEntry::from_skel(skel, materials));
    }

    /// Kits chosen by the map's own faction table rather than by name.
    pub fn set_kits(&mut self, kits: SoldierKits) {
        self.catalog.kits_cache = std::sync::OnceLock::from(kits);
    }

    /// Gives a team a different kit for players whose primary is `class`.
    pub fn set_class_kit(&mut self, axis: bool, class: KitClass, kit: SoldierKit) {
        self.catalog.set_class_kit(axis, class, kit);
    }

    /// The kit whose arms this player's first person wears on a side.
    pub fn set_hands_kit(&mut self, axis: bool, kit: SoldierKit) {
        self.catalog.hands_kits[usize::from(axis)] = Some(kit);
    }

    /// Back to the team's own arms on a side.
    pub fn clear_hands_kit(&mut self, axis: bool) {
        self.catalog.hands_kits[usize::from(axis)] = None;
    }

    /// Adds a finished entry under its model's name, keeping the kits.
    pub fn insert_bound(&mut self, entry: BodyMeshEntry) {
        self.catalog.entries.insert(entry.skel.name.clone(), entry);
    }

    /// The kit worn for outfit `id`, built by the map itself.
    pub fn set_outfit_kit(&mut self, id: u32, kit: SoldierKit) {
        self.catalog.outfit_kits.insert(id, kit);
    }

    pub fn resolve_materials(&mut self, materials: &MaterialDefinitions) {
        for entry in self.catalog.entries.values_mut() {
            entry.resolve_materials(materials);
        }
    }
}

impl BodyMeshCatalog {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&BodyMeshEntry> {
        self.entries.get(name)
    }

    /// The entry and the catalog's own copy of its name.
    pub fn get_named(&self, name: &str) -> Option<(&str, &BodyMeshEntry)> {
        self.entries
            .get_key_value(name)
            .map(|(key, entry)| (key.as_str(), entry))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Soldier bodies a player can wear: every body model with the head and
    /// weapon tags a third-person kit needs, sorted.
    pub fn wearable_bodies(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .entries
            .iter()
            .filter(|(name, entry)| {
                is_wearable_body(name)
                    && body_has_tp_attach_bones(&entry.skel.bone_names)
                    && !is_miniature(entry)
                    && entry.skel.pose.is_some()
                    && !entry.skel.positions.is_empty()
            })
            .map(|(name, _)| name.as_str())
            .collect();
        out.sort_unstable();
        out
    }

    /// Soldier heads, sorted.
    pub fn wearable_heads(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .entries
            .iter()
            .filter(|(name, entry)| is_soldier_head(name) && entry.skel.pose.is_some())
            .map(|(name, _)| name.as_str())
            .collect();
        out.sort_unstable();
        out
    }

    /// The kit for a player who picked `body`: `head` None takes the head
    /// that goes with the body (else the team kit's), Some(None) none at all.
    /// None when `body` is not wearable here.
    pub fn chosen_kit(
        &self,
        axis: bool,
        body: &str,
        head: Option<Option<&str>>,
    ) -> Option<SoldierKit> {
        let entry = self.entries.get(body)?;
        if !is_wearable_body(body) || !body_has_tp_attach_bones(&entry.skel.bone_names) || is_miniature(entry) {
            return None;
        }
        let team = self.kits().kit(axis);
        let head = match head {
            None if body_has_own_head(body) => None,
            Some(Some(name)) if self.entries.contains_key(name) => Some(name.to_owned()),
            Some(Some(_)) | None => head_for_body(body, &self.wearable_heads())
                .or_else(|| team.and_then(|kit| kit.head.clone())),
            Some(None) => None,
        };
        Some(SoldierKit {
            body: body.to_owned(),
            head,
            arms: team.and_then(|kit| kit.arms.clone()),
            nx1_arms: team.and_then(|kit| kit.nx1_arms.clone()),
        })
    }

    /// The soldier drawn for a player whose chosen outfit is not loaded
    /// here: MW2's own pair for the side when this map has it (every map
    /// that is not MW2 borrows it), else the map's team kit, which on an MW2
    /// map is MW2's.
    pub fn fallback_kit(&self, axis: bool) -> Option<std::borrow::Cow<'_, SoldierKit>> {
        let [allies_body, allies_head, axis_body, axis_head] = crate::soldiers::MW2_FALLBACK_SOLDIERS;
        let (body, head) = if axis { (axis_body, axis_head) } else { (allies_body, allies_head) };
        if self.entries.contains_key(body)
            && let Some(kit) = self.chosen_kit(axis, body, Some(Some(head)))
        {
            return Some(std::borrow::Cow::Owned(kit));
        }
        self.kits().kit(axis).map(std::borrow::Cow::Borrowed)
    }

    /// Adds a soldier model that a team kit can name.
    pub fn insert_team_model(&mut self, name: String, entry: BodyMeshEntry) {
        self.kits_cache = std::sync::OnceLock::new();
        self.extra.remove(&name);
        self.entries.insert(name, entry);
    }

    /// Adds a soldier model no team wears, worn through an outfit's kit.
    pub fn insert_guest(&mut self, name: String, entry: BodyMeshEntry) {
        self.extra.insert(name.clone());
        self.entries.insert(name, entry);
    }

    /// The kit worn for outfit `id`.
    pub fn set_outfit_kit(&mut self, id: u32, kit: SoldierKit) {
        self.outfit_kits.insert(id, kit);
    }

    /// Fixes the team kits instead of choosing them from model names.
    pub fn set_team_kits(&mut self, kits: SoldierKits) {
        self.kits_cache = std::sync::OnceLock::new();
        self.team_kits = Some(kits);
    }

    /// Gives a team a different kit for players whose primary is `class`.
    pub fn set_class_kit(&mut self, axis: bool, class: KitClass, kit: SoldierKit) {
        self.class_kits.insert((axis, class), kit);
    }

    /// The kit whose arms this player's first person wears on a side
    /// ([`BodyMeshBuild::set_hands_kit`]).
    pub fn hands_kit(&self, axis: bool) -> Option<&SoldierKit> {
        self.hands_kits[usize::from(axis)].as_ref()
    }

    /// The kit the map built for outfit `id` ([`BodyMeshBuild::set_outfit_kit`]).
    pub fn outfit_kit(&self, id: u32) -> Option<&SoldierKit> {
        self.outfit_kits.get(&id)
    }

    pub fn has_class_kits(&self) -> bool {
        !self.class_kits.is_empty()
    }

    pub fn class_kit(&self, axis: bool, class: KitClass) -> Option<&SoldierKit> {
        self.class_kits.get(&(axis, class))
    }

    pub fn kits(&self) -> &SoldierKits {
        if let Some(kits) = &self.team_kits {
            return kits;
        }
        self.kits_cache.get_or_init(|| {
            let names = |borrowed: bool| -> Vec<String> {
                self.entries
                    .iter()
                    .filter(|(name, entry)| {
                        (borrowed || !self.extra.contains(*name))
                            && (!is_body_model(name)
                                || body_has_tp_attach_bones(&entry.skel.bone_names))
                    })
                    .map(|(name, _)| name.clone())
                    .collect()
            };
            let own = soldier_kits(&names(false));
            if own.allies.is_some() || own.axis.is_some() {
                return own;
            }
            // A map with no soldiers of its own (COD4 and WaW maps play on
            // MW2's content) dresses its teams in the borrowed Sandbox
            // soldiers rather than drawing nobody: MW2's pair when it is here,
            // not whichever outfit the players happened to pick.
            let mut kits = soldier_kits(&names(true));
            let [allies_body, allies_head, axis_body, axis_head] = crate::soldiers::MW2_FALLBACK_SOLDIERS;
            for (kit, body, head) in [
                (&mut kits.allies, allies_body, allies_head),
                (&mut kits.axis, axis_body, axis_head),
            ] {
                if !self.entries.contains_key(body) {
                    continue;
                }
                let picked = kit.take();
                *kit = Some(SoldierKit {
                    body: body.to_owned(),
                    head: self.entries.contains_key(head).then(|| head.to_owned()),
                    arms: picked.as_ref().and_then(|kit| kit.arms.clone()),
                    nx1_arms: picked.and_then(|kit| kit.nx1_arms),
                });
            }
            kits
        })
    }

    pub fn report_lines(&self) -> Vec<String> {
        let kits = self.kits();
        let census = self.material_edge_census();
        let mut lines = vec![format!(
            "bodies: {} captured; materialHandles bound={} unresolved={} absent={}",
            self.entries.len(),
            census.bound,
            census.unresolved,
            census.absent,
        )];
        for (side, kit) in [
            ("allies", kits.allies.as_ref()),
            ("axis", kits.axis.as_ref()),
        ] {
            let Some(kit) = kit else {
                continue;
            };
            if let Some(body) = self.entries.get(&kit.body) {
                lines.push(format!(
                    "bodies: {} bones={} verts={} (rigid={}, blend={}) [{side}]",
                    kit.body,
                    body.bone_count(),
                    body.skel.positions.len(),
                    body.skel.rigid_verts,
                    body.skel.blend_verts,
                ));
            } else {
                lines.push(format!("bodies: {} missing skel [{side}]", kit.body));
            }
            match &kit.head {
                Some(head) => match self.entries.get(head) {
                    Some(h) => lines.push(format!(
                        "  head={} bones={} verts={}",
                        head,
                        h.bone_count(),
                        h.skel.positions.len()
                    )),
                    None => lines.push(format!("  head={head} missing skel")),
                },
                None => lines.push("  head=(none)".into()),
            }
        }
        if kits.allies.is_none() && kits.axis.is_none() && !self.entries.is_empty() {
            lines.push(format!(
                "bodies: {} captured models, no kit resolved",
                self.entries.len()
            ));
        }
        lines
    }

    pub fn kits_have_spine(&self) -> bool {
        let kits = self.kits();
        for kit in [kits.allies.as_ref(), kits.axis.as_ref()]
            .into_iter()
            .flatten()
        {
            let Some(body) = self.entries.get(&kit.body) else {
                return false;
            };
            if !body.has_spine_chain() {
                return false;
            }
        }
        kits.allies.is_some() || kits.axis.is_some()
    }

    pub fn material_edge_census(&self) -> AssetEdgeCensus {
        let mut census = AssetEdgeCensus::default();
        for entry in self.entries.values() {
            for edge in &entry.material_edges {
                census.push(*edge);
            }
        }
        census
    }

    pub fn material_unresolved_hints(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for entry in self.entries.values() {
            for (edge, key) in entry.material_edges.iter().zip(entry.material_keys.iter()) {
                if edge.is_unresolved()
                    && let Some(name) = key.as_ref().map(|key| key.name.as_str())
                    && !name.is_empty()
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
        }
        names.sort_unstable();
        names
    }

    pub fn material_bound_zones(&self) -> String {
        crate::bound_zone_names(
            self.entries
                .values()
                .flat_map(|entry| entry.material_edges.iter()),
        )
    }
}
