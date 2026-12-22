use std::collections::HashMap;

use bevy::prelude::{Mat3, Quat, Transform, Vec3};
use fastfile_iw4::{Ptr, ZoneStream};

use crate::{
    MapXModelAssetKey, MapXModelSceneAsset, MapXModelSceneCatalog, MaterialCatalog, ModelMesh,
    PreparedMapModels, ScriptModelMetadata, ScriptModelPlacement, ScriptModelSceneInstance,
    StaticModelDraw, StaticModelDrawError, StaticModelInstance, StaticModelPlacement,
    build_iw5_static_model_instances, build_iw5_xmodel_mesh, build_static_model_instances,
    build_t5_static_model_instances, build_t5_xmodel_mesh, build_xmodel_mesh, flag_descriptors,
    flag_descriptors_iw5, flag_descriptors_t5, map_script_structs, map_script_structs_iw5,
    map_script_structs_t5, map_use_triggers, map_use_triggers_iw5, map_use_triggers_t5,
    script_brush_model_placements, script_brush_model_placements_iw5,
    script_brush_model_placements_t5, script_model_placements, script_model_placements_iw5,
    script_model_placements_t5,
};

#[derive(Default)]
pub(crate) struct MapXModelCatalog {
    pub shared_surfaces: asset_model::SharedXModelSurfaces,
    meshes: Vec<ModelMesh>,
    direct: HashMap<Ptr, usize>,
    aliases: HashMap<Ptr, Ptr>,
    failed: usize,
    scene_assets: MapXModelSceneCatalog,
    /// CoD Online's model packs, which hold most of its props' surfaces.
    pub codol_models: Option<std::sync::Arc<asset_transport::CodolModelFiles>>,
    /// Props whose surfaces were read from those packs.
    pub codol_streamed: usize,
    /// CoD Online's `common_mp` models, for the props a map names by
    /// reference (`,com_bottle1`) without holding them.
    pub codol_donor: Option<std::sync::Arc<CodolDonorModels>>,
    /// Props taken from those donors.
    pub codol_donated: usize,
    /// Models whose mesh could not be built (for the report).
    pub failed_names: Vec<String>,
    /// Leaves out guns and their parts (a donor walk of CoD Online's
    /// common zones only wants the props maps place).
    pub skip_gun_parts: bool,

    t5_destructibles: HashMap<String, Result<T5DestructibleInitial, &'static str>>,
}

/// A CoD Online gun, view model or gun part (`wea_usp_usp_blk_vmgun`,
/// `sto_…`, `mag_…`). World props such as `weapon_m67_grenade` are kept:
/// maps place them.
fn is_codol_gun_part(name: &str) -> bool {
    const PARTS: [&str; 22] = [
        "wea", "sto", "gri", "rai", "mag", "iro", "for", "muz", "fja", "bar", "sco", "the", "hbs",
        "han", "bip", "eot", "red", "sra", "aco", "gre", "las", "sho",
    ];
    let name = name.trim_start_matches(',');
    name.ends_with("_vmgun")
        || name.starts_with("viewmodel_")
        || name.starts_with("viewhands_")
        || name
            .split_once('_')
            .is_some_and(|(head, _)| PARTS.contains(&head))
}

/// Models walked from CoD Online's `common_mp`, by name, with their
/// surfaces' materials by key so a map's catalog can bind them.
#[derive(Default)]
pub(crate) struct CodolDonorModels {
    pub materials: MaterialCatalog,
    meshes: HashMap<String, (ModelMesh, [Vec<Option<crate::MaterialKey>>; 4])>,
    /// CoD Online's characters, merged from their parts
    /// ([`crate::codol_characters`]).
    characters: Vec<crate::codol_characters::Character>,
    arms: Vec<crate::codol_characters::Arms>,
    /// What players' own looks are built from, and the materials its parts
    /// use (a map takes only those its looks need).
    wardrobe: Option<std::sync::Arc<crate::codol_characters::Wardrobe>>,
    wardrobe_materials: std::sync::Arc<MaterialCatalog>,
}

impl CodolDonorModels {
    pub(crate) fn new(
        materials: MaterialCatalog,
        catalog: MapXModelCatalog,
        built: crate::codol_characters::Built,
    ) -> Self {
        let crate::codol_characters::Built {
            characters,
            arms,
            wardrobe,
        } = built;
        // Every material the wardrobe's parts use, for looks to draw on.
        let wardrobe_materials = std::sync::Arc::new(wardrobe.as_ref().map_or_else(MaterialCatalog::default, |wardrobe| {
            let names = wardrobe.all_material_names();
            let mut all = materials.clone();
            all.retain_materials(|material| names.contains(material.name.as_str()));
            all
        }));
        if wardrobe.is_some() {
            crate::codol_characters::set_menu_materials(std::sync::Arc::clone(&wardrobe_materials));
        }
        let mut meshes = HashMap::new();
        for mesh in catalog.meshes {
            let keys: [Vec<Option<crate::MaterialKey>>; 4] = std::array::from_fn(|lod| {
                mesh.lod_surfaces[lod]
                    .iter()
                    .map(|surface| {
                        let row = materials.materials.get(surface.material?)?;
                        Some(crate::MaterialKey {
                            namespace: row.namespace,
                            name: row.name.as_str().to_owned(),
                        })
                    })
                    .collect()
            });
            let name = mesh.name.trim_start_matches(',').to_owned();
            meshes.entry(name).or_insert((mesh, keys));
        }
        // Only the materials these props and characters use join a map's
        // catalog.
        let mut wanted = std::collections::HashSet::new();
        for (_, keys) in meshes.values() {
            for key in keys.iter().flat_map(|lod| lod.iter().flatten()) {
                wanted.insert(key.name.clone());
            }
        }
        for character in &characters {
            wanted.extend(character.keys.iter().flatten().map(|key| key.name.clone()));
        }
        for arm in &arms {
            wanted.extend(arm.keys.iter().flatten().map(|key| key.name.clone()));
        }
        let mut materials = materials;
        materials.retain_materials(|material| wanted.contains(material.name.as_str()));
        Self {
            materials,
            meshes,
            characters,
            arms,
            wardrobe,
            wardrobe_materials,
        }
    }

    /// The wardrobe's materials for `map`: those the looks registered so far
    /// need, and the rest deferred, for looks put on during the match.
    pub(crate) fn look_materials(&self, map: &std::path::Path) -> Option<MaterialCatalog> {
        let wardrobe = self.wardrobe.as_ref()?;
        let stem = map.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let environment = crate::codol_characters::map_environment(stem);
        let names = crate::codol_characters::look_material_names(wardrobe, environment);
        let mut out = (*self.wardrobe_materials).clone();
        for material in &mut out.materials {
            material.deferred = !names.contains(material.name.as_str());
        }
        Some(out)
    }

    /// Dresses a CoD Online map's teams in CoD Online's characters for the
    /// map's environment: each joins `bodies`, its surfaces bound to
    /// `materials` (the map's catalog, which holds the donor's), and the
    /// teams' kits are set to them.
    pub(crate) fn dress_soldiers(
        &self,
        map: &std::path::Path,
        bodies: &mut crate::BodyMeshBuild,
        fpv: &mut crate::FpvMeshBuild,
        materials: &MaterialCatalog,
        report: &mut Vec<String>,
    ) -> String {
        let bind = |skel: &mut asset_model::ModelSkel, keys: &[Option<crate::MaterialKey>]| {
            for (slot, key) in skel.surface_materials.iter_mut().zip(keys) {
                *slot = key
                    .as_ref()
                    .and_then(|key| materials.material_index_by_key(key))
                    .map(|index| asset_model::WalkLocalMaterialIndex::from_walk(index.order()));
            }
        };
        let stem = map.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let environment = crate::codol_characters::map_environment(stem);
        let mut kits = asset_model::SoldierKits::default();
        let mut classes = 0;
        for character in self.characters.iter().filter(|c| c.environment == environment) {
            let mut skel = character.skel.clone();
            bind(&mut skel, &character.keys);
            bodies.insert_captured(skel, Some(materials));
            if let Some(name) = &character.arms
                && fpv.index_by_name(asset_core::AssetNamespace::Codol, name).is_none()
                && let Some(arm) = self.arms.iter().find(|arm| &arm.name == name)
            {
                let mut skel = arm.skel.clone();
                bind(&mut skel, &arm.keys);
                fpv.insert_in(asset_core::AssetNamespace::Codol, skel, Some(materials));
            }
            let kit = asset_model::SoldierKit {
                body: character.name.clone(),
                head: None,
                arms: character.arms.clone(),
                nx1_arms: None,
            };
            match character.class {
                Some(class) => {
                    classes += 1;
                    bodies.set_class_kit(character.axis, class, kit);
                }
                None if character.axis => kits.axis = Some(kit),
                None => kits.allies = Some(kit),
            }
        }
        // Players' own looks: a kit each by outfit ID, and the local
        // player's arms for each side.
        let mut looks = 0;
        if let Some(wardrobe) = &self.wardrobe {
            let local = crate::codol_characters::local_looks();
            for (id, axis, (mut body, body_keys), arms) in
                crate::codol_characters::build_looks(wardrobe, environment, report)
            {
                bind(&mut body, &body_keys);
                let body_name = body.name.clone();
                bodies.insert_captured(body, Some(materials));
                let arms = arms.map(|(mut skel, keys)| {
                    bind(&mut skel, &keys);
                    let name = skel.name.clone();
                    fpv.insert_in(asset_core::AssetNamespace::Codol, skel, Some(materials));
                    name
                });
                let kit = asset_model::SoldierKit {
                    body: body_name,
                    head: None,
                    arms,
                    nx1_arms: None,
                };
                for (side, worn) in local.iter().enumerate() {
                    if *worn == Some(id) {
                        bodies.set_hands_kit(side == 1, kit.clone());
                    }
                }
                let _ = axis;
                bodies.set_outfit_kit(id, kit);
                looks += 1;
            }
        }
        let line = format!(
            "codol characters: {stem} ({environment}) {looks} looks, allies={} axis={}, {classes} class kits, arms {}/{}",
            kits.allies.as_ref().map_or("none", |kit| kit.body.as_str()),
            kits.axis.as_ref().map_or("none", |kit| kit.body.as_str()),
            kits.allies.as_ref().and_then(|kit| kit.arms.as_deref()).unwrap_or("none"),
            kits.axis.as_ref().and_then(|kit| kit.arms.as_deref()).unwrap_or("none"),
        );
        if kits.allies.is_some() || kits.axis.is_some() {
            bodies.set_kits(kits);
        }
        line
    }

    pub(crate) fn len(&self) -> usize {
        self.meshes.len()
    }

    /// The model called `name`, its surfaces bound to `materials`' rows.
    fn mesh_for(&self, name: &str, materials: &MaterialCatalog) -> Option<ModelMesh> {
        let (mesh, keys) = self.meshes.get(name)?;
        let mut mesh = mesh.clone();
        for (lod, surfaces) in mesh.lod_surfaces.iter_mut().enumerate() {
            for (surface, key) in surfaces.iter_mut().zip(&keys[lod]) {
                surface.material = key
                    .as_ref()
                    .and_then(|key| materials.material_index_by_key(key))
                    .map(|index| index.order());
            }
        }
        Some(mesh)
    }
}

struct T5DestructibleInitial {
    definition: std::sync::Arc<xmodel_runtime::T5DestructibleDef>,
    model: MapXModelAssetKey,
    hide_parts: xmodel_runtime::HidePartBits,
}

impl MapXModelCatalog {
    /// The models' scene assets, as walked so far.
    pub(crate) fn scene_assets(&self) -> &MapXModelSceneCatalog {
        &self.scene_assets
    }

    pub(crate) fn take_named_mesh(&mut self, name: &str) -> Option<ModelMesh> {
        let index = self.meshes.iter().position(|mesh| mesh.name == name)?;
        self.direct.retain(|_, slot| *slot != index);
        for slot in self.direct.values_mut() {
            if *slot > index {
                *slot -= 1;
            }
        }
        Some(self.meshes.remove(index))
    }

    pub(crate) fn set_capture_zone(&mut self, zone: crate::ZoneOwner) {
        self.scene_assets.set_capture_zone(zone);
    }

    pub(crate) fn capture(
        &mut self,
        stream: &ZoneStream<'_>,
        materials: &MaterialCatalog,
        slot: Ptr,
        insert_slot: Option<Ptr>,
        strings: &fastfile_iw4::ScriptStrings,
        phys_presets: &crate::PhysPresetCatalog,
    ) {
        let Some(geometry) = stream.xmodel() else {
            self.failed += 1;
            return;
        };
        let slot_live = geometry.phys_preset.is_some();
        let named = geometry
            .phys_preset
            .and_then(|preset_slot| phys_presets.at_slot(preset_slot))
            .is_some();
        self.scene_assets.note_xmodel_phys_preset(slot_live, named);
        let Some(name) = geometry.name.and_then(|p| stream.cstr(p).ok()) else {
            self.failed += 1;
            return;
        };
        if self.skip_gun_parts && is_codol_gun_part(name) {
            return;
        }
        let scene_key = MapXModelAssetKey(name.to_owned());
        let files = self.codol_models.clone().filter(|_| stream.is_codol());
        let read = |surfaces: &str| -> Option<Vec<u8>> {
            match files.as_ref()?.read(surfaces)? {
                Ok(bytes) => Some(bytes),
                Err(error) => {
                    diag::warn!(World, "CoD Online surfaces models/{surfaces}: {error}");
                    None
                }
            }
        };
        if files.is_some() {
            // The scene skeleton reads the same surfaces through the shared set.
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
                if !self.shared_surfaces.contains(surfaces)
                    && let Some(bytes) = read(surfaces)
                    && self.shared_surfaces.insert_codol_file(surfaces, &bytes)
                {
                    self.codol_streamed += 1;
                }
            }
        }
        let scene_asset = asset_model::capture_xmodel_skel_with_shared(
            stream,
            strings,
            geometry,
            Some(materials),
            &self.shared_surfaces,
        )
        .map(|skel| MapXModelSceneAsset::Iw4(std::sync::Arc::new(skel)))
        .unwrap_or(MapXModelSceneAsset::Unavailable {
            reason: "IW4 XModel scene skeleton capture failed",
        });
        self.scene_assets.insert(scene_key, scene_asset);
        let mesh = if files.is_some() {
            asset_world::build_xmodel_mesh_with_files(
                stream,
                geometry,
                Some(materials),
                Some(&read),
            )
        } else {
            build_xmodel_mesh(stream, geometry, Some(materials))
        };
        let mesh = mesh.ok().or_else(|| {
            let donor = self.codol_donor.as_ref()?;
            let mesh = donor.mesh_for(name.trim_start_matches(','), materials)?;
            self.codol_donated += 1;
            Some(mesh)
        });
        let Some(mesh) = mesh else {
            self.failed += 1;
            self.failed_names.push(name.to_owned());
            return;
        };
        let index = self.meshes.len();
        self.meshes.push(mesh);
        self.direct.insert(slot, index);
        if let Some(insert_slot) = insert_slot {
            self.direct.insert(insert_slot, index);
        }
    }

    pub(crate) fn capture_t5(
        &mut self,
        stream: &fastfile_t5::ZoneStream<'_>,
        materials: &MaterialCatalog,
        slot: fastfile_t5::Ptr,
        insert_slot: Option<fastfile_t5::Ptr>,
        strings: &fastfile_t5::ScriptStrings,
    ) {
        let Some(geometry) = stream.latest_xmodel() else {
            self.failed += 1;
            return;
        };
        let Ok(mesh) = build_t5_xmodel_mesh(stream, geometry, Some(materials)) else {
            self.failed += 1;
            return;
        };
        let scene_key = MapXModelAssetKey(mesh.name.clone());
        let scene_asset = crate::capture_xmodel_skel_t5(stream, strings, geometry, materials)
            .map(|skel| MapXModelSceneAsset::T5(std::sync::Arc::new(skel)))
            .unwrap_or(MapXModelSceneAsset::Unavailable {
                reason: "T5 XModel scene skeleton capture failed",
            });
        self.scene_assets.insert(scene_key, scene_asset);
        let index = self.meshes.len();
        self.meshes.push(mesh);
        let slot = Ptr {
            block: slot.block,
            offset: slot.offset,
        };
        self.direct.insert(slot, index);
        if let Some(insert_slot) = insert_slot {
            self.direct.insert(
                Ptr {
                    block: insert_slot.block,
                    offset: insert_slot.offset,
                },
                index,
            );
        }
    }

    pub(crate) fn capture_t5_destructible(
        &mut self,
        stream: &fastfile_t5::ZoneStream<'_>,
        header: fastfile_t5::Ptr,
        strings: &fastfile_t5::ScriptStrings,
        fx: &crate::FxCatalog,
    ) -> fastfile_t5::Result<()> {
        use fastfile_t5::ZonePtr;
        let ZonePtr::Offset(name) = stream.ptr_at(header, 0)? else {
            return Ok(());
        };
        let name = stream.cstr(stream.resolve_alias(name))?.to_owned();
        let initial = (|| {
            let pristine = stream.ptr_at(header, 8).ok()? != ZonePtr::Null;
            let model_slot = header.at(if pristine { 8 } else { 4 });
            let model = self
                .name_at_slot(Ptr {
                    block: model_slot.block,
                    offset: model_slot.offset,
                })?
                .to_owned();
            let read_string = |p, offset| -> Option<Option<String>> {
                match stream.ptr_at(p, offset).ok()? {
                    ZonePtr::Null => Some(None),
                    ZonePtr::Offset(p) => {
                        Some(Some(stream.cstr(stream.resolve_alias(p)).ok()?.to_owned()))
                    }
                    _ => None,
                }
            };
            let count = usize::try_from(stream.i32_at(header, 12).ok()?).ok()?;
            let ZonePtr::Offset(pieces_ptr) = stream.ptr_at(header, 16).ok()? else {
                return None;
            };
            let pieces_ptr = stream.resolve_alias(pieces_ptr);
            let mut pieces = Vec::with_capacity(count);
            for i in 0..count {
                let p = pieces_ptr.at(i * 0x138);
                let mut stages = Vec::with_capacity(5);
                for j in 0..5 {
                    let st = p.at(j * 0x30);
                    let bone = stream.u16_at(st, 0).ok()?;
                    let break_effect = if stream.ptr_at(st, 16).ok()? == ZonePtr::Null {
                        None
                    } else {
                        Some(
                            fx.name_at_slot(Ptr {
                                block: st.block,
                                offset: st.offset + 16,
                            })?
                            .to_owned(),
                        )
                    };
                    let mut spawn_models = [None, None, None];
                    for (k, value) in spawn_models.iter_mut().enumerate() {
                        if stream.ptr_at(st, 32 + k * 4).ok()? != ZonePtr::Null {
                            *value = Some(
                                self.name_at_slot(Ptr {
                                    block: st.block,
                                    offset: st.at(32 + k * 4).offset,
                                })?
                                .to_owned(),
                            );
                        }
                    }
                    stages.push(xmodel_runtime::T5DestructibleStage {
                        show_bone: if bone == 0 {
                            None
                        } else {
                            Some(strings.get(stream, bone)?.to_owned())
                        },
                        break_health: stream.f32_at(st, 4).ok()?,
                        max_time: stream.f32_at(st, 8).ok()?,
                        flags: stream.u32_at(st, 12).ok()?,
                        break_effect,
                        break_sound: read_string(st, 20)?,
                        break_notify: read_string(st, 24)?,
                        loop_sound: read_string(st, 28)?,
                        has_phys_preset: stream.ptr_at(st, 44).ok()? != ZonePtr::Null,
                        spawn_models,
                    });
                }
                let mut hide_bones = [0; 5];
                for (j, word) in hide_bones.iter_mut().enumerate() {
                    *word = stream.u32_at(p, 0x124 + j * 4).ok()?;
                }
                pieces.push(xmodel_runtime::T5DestructiblePiece {
                    stages: stages.try_into().ok()?,
                    parent_piece: stream.slice_at(p, 0xf0, 1).ok()?[0],
                    parent_damage_percent: stream.f32_at(p, 0xf4).ok()?,
                    bullet_damage_scale: stream.f32_at(p, 0xf8).ok()?,
                    explosive_damage_scale: stream.f32_at(p, 0xfc).ok()?,
                    health: stream.i32_at(p, 0x110).ok()?,
                    hide_bones,
                });
            }
            let base_slot = header.at(4);
            let definition = std::sync::Arc::new(xmodel_runtime::T5DestructibleDef {
                name: name.clone(),
                model: self
                    .name_at_slot(Ptr {
                        block: base_slot.block,
                        offset: base_slot.offset,
                    })?
                    .to_owned(),
                pieces,
                client_only: stream.i32_at(header, 20).ok()? != 0,
            });
            let hide_parts = if pristine {
                xmodel_runtime::HidePartBits::from_words([0; 6])
            } else {
                let MapXModelSceneAsset::T5(skel) = self.scene_assets.get_name(&model)? else {
                    return None;
                };
                let health: Vec<_> = definition.pieces.iter().map(|p| p.health as i16).collect();
                definition.hide_parts(&health, &skel.bone_names)
            };
            Some(T5DestructibleInitial {
                definition,
                model: MapXModelAssetKey(model),
                hide_parts,
            })
        })()
        .ok_or("T5 DestructibleDef initial model/parts capture failed");
        self.t5_destructibles.insert(name, initial);
        Ok(())
    }

    pub(crate) fn capture_iw5(
        &mut self,
        stream: &fastfile_iw5::ZoneStream<'_>,
        materials: &MaterialCatalog,
        slot: fastfile_iw5::Ptr,
        insert_slot: Option<fastfile_iw5::Ptr>,
        strings: &fastfile_iw5::ScriptStrings,
    ) {
        let Some(geometry) = stream.latest_xmodel() else {
            self.failed += 1;
            return;
        };
        let Ok(mesh) = build_iw5_xmodel_mesh(stream, geometry, Some(materials)) else {
            self.failed += 1;
            return;
        };
        let scene_key = MapXModelAssetKey(mesh.name.clone());
        let scene_asset = crate::capture_xmodel_skel_iw5(stream, strings, geometry, materials)
            .map(|skel| MapXModelSceneAsset::Iw5(std::sync::Arc::new(skel)))
            .unwrap_or(MapXModelSceneAsset::Unavailable {
                reason: "IW5 XModel scene skeleton capture failed",
            });
        self.scene_assets.insert(scene_key, scene_asset);
        let index = self.meshes.len();
        self.meshes.push(mesh);
        let slot = Ptr {
            block: slot.block,
            offset: slot.offset,
        };
        self.direct.insert(slot, index);
        if let Some(insert_slot) = insert_slot {
            self.direct.insert(
                Ptr {
                    block: insert_slot.block,
                    offset: insert_slot.offset,
                },
                index,
            );
        }
    }

    /// A COD4 model mesh, built as the model loaded, under the slot it
    /// loaded at.
    /// Removes every captured mesh surface whose material `hide` names.
    pub(crate) fn drop_surfaces(&mut self, hide: impl Fn(usize) -> bool) {
        for mesh in &mut self.meshes {
            for lod in &mut mesh.lod_surfaces {
                lod.retain(|surf| !surf.material.is_some_and(&hide));
            }
        }
    }

    /// A COD4/WaW map model's scene skeleton, for script models.
    pub(crate) fn insert_scene_skel(&mut self, name: String, skel: asset_model::ModelSkel) {
        self.scene_assets.insert(
            MapXModelAssetKey(name),
            MapXModelSceneAsset::Iw4(std::sync::Arc::new(skel)),
        );
    }

    pub(crate) fn capture_iw3(&mut self, mesh: ModelMesh, slot: Ptr, insert_slot: Option<Ptr>) {
        let index = self.meshes.len();
        self.meshes.push(mesh);
        self.direct.insert(slot, index);
        if let Some(insert_slot) = insert_slot {
            self.direct.insert(insert_slot, index);
        }
    }

    pub(crate) fn note_failed(&mut self) {
        self.failed += 1;
    }

    pub(crate) fn alias(&mut self, slot: Ptr, target: Ptr) {
        self.aliases.insert(slot, target);
    }

    pub(crate) fn mesh_index(&self, slot: Ptr) -> Option<usize> {
        let mut current = slot;
        for _ in 0..self.aliases.len().saturating_add(1) {
            if let Some(&index) = self.direct.get(&current) {
                return Some(index);
            }
            current = *self.aliases.get(&current)?;
        }
        None
    }

    pub(crate) fn captured_meshes(&self) -> &[ModelMesh] {
        &self.meshes
    }

    pub(crate) fn name_at_slot(&self, slot: Ptr) -> Option<&str> {
        let index = self.mesh_index(slot)?;
        Some(self.meshes[index].name.as_str())
    }

    pub(crate) fn attach_t5_clip_models(
        &self,
        stream: &fastfile_t5::ZoneStream<'_>,
        geometry: fastfile_t5::ClipMapGeometry,
        clip: &mut crate::ClipCollision,
    ) -> Result<usize, crate::ClipCollisionError> {
        use crate::ClipCollisionError::{MissingTables, Truncated};
        let Some(rows) = geometry.static_models else {
            return if geometry.static_model_count == 0 {
                Ok(0)
            } else {
                Err(MissingTables)
            };
        };
        // A row whose model is null, or lives in another zone, only loses
        // its own collision: the map's brushes must not go with it.
        let mut skipped = 0;
        for index in 0..geometry.static_model_count {
            let row = rows.at(index * fastfile_t5::size::C_STATIC_MODEL);
            let slot = row.at(fastfile_t5::size::C_STATIC_MODEL_XMODEL_OFF);
            let Some(name) = self.name_at_slot(Ptr {
                block: slot.block,
                offset: slot.offset,
            }) else {
                skipped += 1;
                continue;
            };
            let Some(MapXModelSceneAsset::T5(skel)) = self.scene_assets.get_name(name) else {
                skipped += 1;
                continue;
            };
            let Some(contents) = skel.contents else {
                skipped += 1;
                continue;
            };
            let read = |offset| stream.f32_at(row, offset).map_err(|_| Truncated);
            let origin = [read(8)?, read(12)?, read(16)?];
            let mut inv_scaled_axis = [[0.0; 3]; 3];
            let mut bounds_mid = [0.0; 3];
            let mut bounds_half = [0.0; 3];

            for axis in 0..3 {
                for (column, value) in inv_scaled_axis[axis].iter_mut().enumerate() {
                    *value = read(20 + (axis * 3 + column) * 4)?;
                }
                let min = read(56 + axis * 4)?;
                let max = read(68 + axis * 4)?;
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(Truncated);
                }
                bounds_mid[axis] = (min + max) * 0.5;
                bounds_half[axis] = (max - min) * 0.5;
            }
            let coll = clipmap_iw4::XModelColl {
                coll_lod: skel.coll_lod,
                contents,
                surfs: skel
                    .coll_surfs
                    .iter()
                    .map(|surf| clipmap_iw4::XModelCollSurf {
                        midpoint: surf.midpoint,
                        half_size: surf.half_size,
                        bone_idx: i32::from(surf.bone),
                        contents: surf.contents,
                        surf_flags: surf.surf_flags,
                        tris: surf
                            .tris
                            .iter()
                            .map(|tri| clipmap_iw4::XModelCollTri {
                                plane: tri.plane,
                                svec: tri.svec,
                                tvec: tri.tvec,
                            })
                            .collect(),
                    })
                    .collect(),
            };
            clip.static_models.push(crate::ClipPlacedStaticModel {
                index: index as u32,
                name: name.to_owned(),
                model: clipmap_iw4::ClipStaticModel {
                    origin,
                    inv_scaled_axis,
                    bounds_mid,
                    bounds_half,
                    coll,
                },
            });
        }
        Ok(skipped)
    }

    pub(crate) fn phys_preset_slot_n(&self) -> usize {
        self.scene_assets.phys_preset_slot_n()
    }

    pub(crate) fn phys_preset_name_hint_n(&self) -> usize {
        self.scene_assets.phys_preset_name_hint_n()
    }

    pub(crate) fn captured_model_n(&self) -> usize {
        self.scene_assets.len()
    }

    pub(crate) fn set_dynent_phys_preset_n(&mut self, n: usize) {
        self.scene_assets.set_dynent_phys_preset_n(n);
    }
}

pub(crate) fn build_static_model_draw(
    stream: &ZoneStream<'_>,
    geometry: fastfile_iw4::GfxWorldGeometry,
    catalog: MapXModelCatalog,
) -> PreparedMapModels {
    let (placements, static_error) = match build_static_model_instances(stream, geometry) {
        Ok(placements) => (placements, None),
        Err(_) => (
            Vec::new(),
            Some(StaticModelDrawError::InstancesUnavailable {
                smodel_count: geometry.smodel_count,
            }),
        ),
    };
    let scripts = script_model_placements(stream);
    let brushes = script_brush_model_placements(stream);
    let use_triggers = map_use_triggers(stream);
    let descriptors = flag_descriptors(stream);
    let structs = map_script_structs(stream);
    link_model_placements(
        placements,
        static_error,
        &scripts,
        brushes,
        use_triggers,
        descriptors,
        structs,
        catalog,
        geometry.smodel_count,
    )
}

pub(crate) fn build_t5_static_model_draw(
    stream: &fastfile_t5::ZoneStream<'_>,
    geometry: fastfile_t5::GfxWorldGeometry,
    catalog: MapXModelCatalog,
) -> PreparedMapModels {
    let (placements, static_error) = match build_t5_static_model_instances(stream, geometry) {
        Ok(placements) => (placements, None),
        Err(_) => (
            Vec::new(),
            Some(StaticModelDrawError::InstancesUnavailable {
                smodel_count: geometry.smodel_count,
            }),
        ),
    };
    let mut scripts = script_model_placements_t5(stream);
    let mut brushes = script_brush_model_placements_t5(stream);
    let mut use_triggers = map_use_triggers_t5(stream);
    normalize_bomb_sites(
        &mut scripts,
        &mut brushes,
        &mut use_triggers,
        "bombzone_dem",
    );
    let descriptors = flag_descriptors_t5(stream);
    let structs = map_script_structs_t5(stream);
    link_model_placements(
        placements,
        static_error,
        &scripts,
        brushes,
        use_triggers,
        descriptors,
        structs,
        catalog,
        geometry.smodel_count,
    )
}

pub(crate) fn build_iw5_static_model_draw(
    stream: &fastfile_iw5::ZoneStream<'_>,
    geometry: fastfile_iw5::GfxWorldGeometry,
    catalog: MapXModelCatalog,
) -> PreparedMapModels {
    let (placements, static_error) = match build_iw5_static_model_instances(stream, geometry) {
        Ok(placements) => (placements, None),
        Err(_) => (
            Vec::new(),
            Some(StaticModelDrawError::InstancesUnavailable {
                smodel_count: geometry.smodel_count,
            }),
        ),
    };
    let mut scripts = script_model_placements_iw5(stream);
    let mut brushes = script_brush_model_placements_iw5(stream);
    let mut use_triggers = map_use_triggers_iw5(stream);
    normalize_bomb_sites(&mut scripts, &mut brushes, &mut use_triggers, "dd_bombzone");
    let descriptors = flag_descriptors_iw5(stream);
    let structs = map_script_structs_iw5(stream);
    link_model_placements(
        placements,
        static_error,
        &scripts,
        brushes,
        use_triggers,
        descriptors,
        structs,
        catalog,
        geometry.smodel_count,
    )
}

fn normalize_bomb_sites(
    scripts: &mut [crate::ScriptModelPlacement],
    brushes: &mut [crate::ScriptBrushModelPlacement],
    triggers: &mut [crate::MapUseTrigger],
    demolition_tag: &str,
) {
    let has_dedicated_sites = ["a", "b"].into_iter().all(|label| {
        triggers.iter().any(|trigger| {
            trigger.targetname == demolition_tag
                && trigger.script_label.trim_start_matches('_') == label
        })
    });
    let normalize = |value: &mut String| {
        *value = value
            .split_ascii_whitespace()
            .map(|token| {
                if token == demolition_tag {
                    "bombzone"
                } else if token == "bombzone" && has_dedicated_sites {
                    "sd_bombzone"
                } else {
                    token
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    };
    for script in scripts {
        normalize(&mut script.gameobject);
    }
    for brush in brushes {
        normalize(&mut brush.gameobject);
    }
    for trigger in triggers {
        normalize(&mut trigger.gameobject);
        if trigger.targetname == demolition_tag {
            trigger.targetname = if trigger
                .script_label
                .trim_start_matches('_')
                .eq_ignore_ascii_case("c")
            {
                "dd_overtime_bombzone"
            } else {
                "bombzone"
            }
            .to_owned();
        } else if trigger.targetname == "bombzone" && has_dedicated_sites {
            trigger.targetname = "sd_bombzone".to_owned();
        }
    }
}

pub(crate) fn link_model_placements(
    placements: Vec<StaticModelInstance>,
    mut static_error: Option<StaticModelDrawError>,
    scripts: &[ScriptModelPlacement],
    script_brush_models: Vec<crate::ScriptBrushModelPlacement>,
    map_use_triggers: Vec<crate::MapUseTrigger>,
    flag_descriptors: Vec<crate::FlagDescriptor>,
    script_structs: Vec<crate::MapScriptStruct>,
    mut catalog: MapXModelCatalog,
    smodel_count: usize,
) -> PreparedMapModels {
    if static_error.is_none() && placements.len() != smodel_count {
        static_error = Some(StaticModelDrawError::PlacementCountMismatch {
            decoded: placements.len(),
            smodel_count,
        });
    }
    let mut remap = vec![None; catalog.meshes.len()];
    let mut used = Vec::new();
    let mut gaps = catalog.failed;
    let mut instances: Vec<Option<StaticModelPlacement>> = vec![None; smodel_count];
    let mut script_instances = Vec::with_capacity(scripts.len());

    let mut take_mesh = |source_mesh: usize| -> usize {
        match remap[source_mesh] {
            Some(mesh) => mesh,
            None => {
                let mesh = used.len();
                remap[source_mesh] = Some(mesh);
                used.push(source_mesh);
                mesh
            }
        }
    };

    if static_error.is_none() {
        for (slot, placement) in placements.into_iter().enumerate() {
            let Some(source_mesh) = catalog.mesh_index(placement.model_slot) else {
                gaps += 1;
                continue;
            };
            let mesh = take_mesh(source_mesh);
            let basis = Mat3::from_cols(
                Vec3::from_array(placement.axis[0]),
                Vec3::from_array(placement.axis[1]),
                Vec3::from_array(placement.axis[2]),
            );
            instances[slot] = Some(StaticModelPlacement {
                mesh,
                transform: Transform {
                    translation: Vec3::from_array(placement.origin),
                    rotation: Quat::from_mat3(&basis),
                    scale: Vec3::splat(placement.scale),
                },
                origin: placement.origin,
                axis: placement.axis,
                scale: placement.scale,
                cull_dist: placement.cull_dist,
                reflection_probe_index: placement.reflection_probe_index,
                primary_light_index: placement.primary_light_index,
                flags: placement.flags,
            });
        }
    } else {
        gaps = gaps.saturating_add(smodel_count);
    }

    let mut script_gaps = 0usize;
    for placement in scripts {
        let initial = catalog.t5_destructibles.get(&placement.destructible_def);
        let current_model = match initial {
            Some(Ok(initial)) => initial.model.clone(),
            _ if !placement.destructible_def.is_empty() => {
                MapXModelAssetKey(placement.destructible_def.clone())
            }
            _ => MapXModelAssetKey(placement.model.clone()),
        };
        if catalog.scene_assets.get(&current_model).is_none() {
            script_gaps += 1;
            catalog.scene_assets.insert(
                current_model.clone(),
                MapXModelSceneAsset::Unavailable {
                    reason: "map XModel was not captured as a scene asset",
                },
            );
        }
        let mut dobj_state =
            xmodel_runtime::DObjSemanticState::bind_pose(current_model.0.clone(), 1, 1);
        match initial {
            Some(Ok(initial)) => dobj_state.hide_part_bits = initial.hide_parts,
            Some(Err(reason)) => {
                catalog.scene_assets.insert(
                    current_model.clone(),
                    MapXModelSceneAsset::Unavailable { reason },
                );
            }
            None if !placement.destructible_def.is_empty() => {
                catalog.scene_assets.insert(
                    current_model.clone(),
                    MapXModelSceneAsset::Unavailable {
                        reason: "T5 MapEnts DestructibleDef was not captured",
                    },
                );
            }
            None => {}
        }
        let [pitch, yaw, roll] = placement.angles.map(f32::to_radians);
        script_instances.push(ScriptModelSceneInstance {
            id: placement.id,
            dobj_state,
            current_model,
            transform: Transform {
                translation: Vec3::from_array(placement.origin),
                rotation: Quat::from_euler(bevy::math::EulerRot::ZYX, yaw, pitch, roll),
                scale: Vec3::ONE,
            },
            lighting_origin: placement.lighting_origin.unwrap_or(placement.origin),
            metadata: ScriptModelMetadata {
                gameobject: placement.gameobject.clone(),
                targetname: placement.targetname.clone(),
                script_noteworthy: placement.script_noteworthy.clone(),
                destructible_type: placement.destructible_type.clone(),
                destructible_def: placement.destructible_def.clone(),
                t5_destructible: initial
                    .and_then(|row| row.as_ref().ok())
                    .map(|row| row.definition.clone()),
                target: placement.target.clone(),
                script_exploder: placement.script_exploder.clone(),
                brush_link: placement.brush_link.clone(),
                script_accumulate: placement.script_accumulate,
                script_threshold: placement.script_threshold,
                script_destructable_area: placement.script_destructable_area.clone(),
                script_fxid: placement.script_fxid.clone(),
            },
        });
    }

    let mut meshes = catalog.meshes.into_iter().map(Some).collect::<Vec<_>>();
    let meshes = used
        .into_iter()
        .filter_map(|index| meshes.get_mut(index).and_then(Option::take))
        .collect();
    PreparedMapModels {
        static_draw: StaticModelDraw {
            meshes,
            placements: instances,
            gaps,
        },
        static_error,
        scene_assets: catalog.scene_assets,
        script_instances,
        script_brush_models,
        map_use_triggers,
        flag_descriptors,
        script_structs,
        script_gaps,
    }
}

pub(super) fn decode_reflection_probes(
    report: &mut Vec<String>,
    draw: &asset_world::WorldDraw,
    materials: &MaterialCatalog,
) -> Vec<Option<bevy::prelude::Image>> {
    let images: Vec<_> = draw
        .reflection_probes
        .iter()
        .map(|probe| {
            let source = materials.images.get(probe.image?)?;
            if let Some(decoded) = &source.decoded {
                return Some(decoded.as_ref().clone());
            }
            asset_material::decode_reflection_probe_cubemap(source)
                .map_err(|error| {
                    report.push(format!("reflection probe {} gap: {error}", source.name))
                })
                .ok()
        })
        .collect();
    report.push(format!(
        "reflection probes: {}/{} cubemaps decoded",
        images.iter().flatten().count(),
        images.len()
    ));
    images
}

pub(super) fn smodel_lighting_samples(
    report: &mut Vec<String>,
    grid: &asset_model::OwnedLightGrid,
    origins: Vec<(usize, [f32; 3])>,
    placements: &[Option<StaticModelPlacement>],
    clip: Option<&asset_world::ClipCollision>,
) -> Vec<asset_model::SmodelLightingSample> {
    use asset_model::model_lighting::{
        build_smodel_lighting_samples_with_sight, census_lit_fragment_tiles,
    };
    use lighting_iw4::LIGHT_GRID_SIGHT_CONTENT_MASK as MASK;
    let origins: Vec<_> = origins
        .into_iter()
        .filter(|(slot, _)| placements.get(*slot).is_some_and(Option::is_some))
        .collect();
    let tiles = match clip {
        Some(clip_map) => {
            let clear = |start, end| clip_map.box_sight_clear(start, end, MASK);
            let (tiles, census) =
                build_smodel_lighting_samples_with_sight(&grid.view(), &origins, Some(&clear));
            report.push(format!(
                "smodel lighting: lit={} / candidates={} (blocked row={} trunc={} empty={}; CM sight mask=0x{MASK:x} corners need={} cleared={} suppressed={})",
                census.lit,
                census.candidates,
                census.blocked_unmodelled_row,
                census.blocked_truncated,
                census.blocked_no_live_corner,
                census.corners_needing_sight,
                census.corners_needing_sight.saturating_sub(census.corners_sight_suppressed),
                census.corners_sight_suppressed,
            ));
            tiles
        }
        None => {
            let (tiles, census) =
                build_smodel_lighting_samples_with_sight(&grid.view(), &origins, None);
            report.push(format!(
                "smodel lighting: lit={} / candidates={} (no clipmap — needsTrace corners suppressed; blocked row={} trunc={} empty={})",
                census.lit,
                census.candidates,
                census.blocked_unmodelled_row,
                census.blocked_truncated,
                census.blocked_no_live_corner,
            ));
            tiles
        }
    };
    if let Some(frag) = census_lit_fragment_tiles(&tiles) {
        report.push(format!(
            "smodel lit_fragment mid-grey: tiles={} lum min={:.4} max={:.4} mean={:.4} (specular=0)",
            frag.tiles, frag.lum_min, frag.lum_max, frag.lum_mean
        ));
    }
    tiles
}
