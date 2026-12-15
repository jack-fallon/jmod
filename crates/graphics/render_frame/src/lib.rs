pub mod code_math;
pub mod code_mesh;
pub mod entries;
pub mod exec;
pub mod geometry;
pub mod gpu_contract;
pub mod packet;
pub mod packing;
pub mod products;
pub mod retained;
pub mod sun_effects;
pub mod sun_shadow;
pub mod texture_bind;

pub use code_mesh::{
    CODE_MESH_ARGS_CAP, CODE_MESH_ARGS_STRIDE, CODE_MESH_INDEX_CAP, CODE_MESH_VERT_CAP,
    CODE_MESH_VERT_STRIDE, CODE_MESH_WARN_ARGS, CODE_MESH_WARN_INDS, CODE_MESH_WARN_VERTS,
    GfxMeshData, r_get_code_mesh_args, r_get_code_mesh_verts, r_reserve_code_mesh,
    r_reserve_code_mesh_indices, r_reserve_code_mesh_verts, r_shrink_code_mesh_verts,
};
pub use entries::{
    GfxSmodelRigidEntry, GfxTrianglesListEntry, GfxXModelRigidEntry, SMODEL_RIGID_ENTRY_STRIDE,
    SmodelPretessRange, TRIANGLES_LIST_ENTRY_STRIDE, XMODEL_RIGID_ENTRY_STRIDE,
    smodel_rigid_index_run_continues, triangles_list_run_continues,
    xmodel_rigid_index_run_continues,
};
pub use exec::{MaterialExecFrame, OutdoorLookup, SpotShadowReceiver};
pub use geometry::{
    DYNAMIC_INDEX_BUFFER_CAPACITY, RetailPackedVertexRefusal, RetailWorldVertexRefusal,
    SmodelVertex, SurfaceLightmapId, SurfaceReflectionProbeId, SurfaceSamplerInputs, WorldVertex,
    xmodel_tess_info_packed_arm, xmodel_tess_info_vert_decl_type,
};
pub use gpu_contract::{
    TEXTURE_TABLE_2D_CAPACITY, TEXTURE_TABLE_3D_CAPACITY, TEXTURE_TABLE_CUBE_CAPACITY,
    TEXTURE_TABLE_SAMPLER_CAPACITY, WgpuBindLayoutEntry, WgpuBindingKind, WgpuLayoutRefusal,
    WgpuPassLayout, WgpuShaderVisibility, WgpuVertexAttribute, WgpuVertexBufferLayout,
    WgpuVertexFormat, derive_wgpu_pass_layout, texture_table_bind_entries,
};
pub use packet::{
    FRONTEND_DRAW_LISTS_DWORDS, LIST_TOKEN, PackedFrontendLists, SRC_PRETESS_COUNT,
    SRC_PRETESS_PTR, SRC_SMODEL_CACHED_BYTES, SRC_SMODEL_CACHED_PTR, SRC_SMODEL_PRETESS_BYTES,
    SRC_SMODEL_PRETESS_PTR, SRC_SMODEL_RIGID_COUNT, SRC_SMODEL_RIGID_PTR, SRC_SMODEL_SKINNED_BYTES,
    SRC_SMODEL_SKINNED_PTR, SRC_WORLD_COUNT, SRC_WORLD_PTR, SRC_XMODEL_RIGID_COUNT,
    SRC_XMODEL_RIGID_PTR,
};
pub use products::{
    FrameProduct, FrameProductKind, FrameProductStatus, FrameProductsSnapshot, MissingProductCause,
    PACKED_SEGMENT_OWNERS, PackedSegment, PackedSegments, ProductTarget, RenderFocusFrame,
    SourceRevisions, SpotShadowFrameSlot, publish_rows,
};
pub use retained::{
    BspCameraLane, LightAttenuationBind, RENDER_FX_DEPTH_HACK, RetainedDrawItem, RetainedDrawKind,
    T5LightFalloffPack, XMODEL_OBJECT_ID_VIEWMODEL, host_viewmodel_render_fx_flags, DEPTH_HACK_SCENE_ENTNUM, depth_hack_scene_entnum,
};
pub use sun_effects::{SunEffectsDef, SunEffectsFrame, angular_lerp};
pub use sun_shadow::{
    SUN_SHADOW_CASTER_TECH, SUN_SHADOW_FORCED_PROFILE, SUN_SHADOW_MAX_CLIP_PLANES,
    SUN_SHADOW_PARTITION_COUNT, SunShadowAtlasProfile, SunShadowCasterLists, SunShadowClipPlanes,
    SunShadowForcedFrame, SunShadowPartition, SunShadowPartitionLists, SunShadowReceiverConstants,
    SunShadowViewport,
};
pub use texture_bind::TextureBindIdentity;

/// How much snow lies on the ground, 0 to 1: Studio's weather sets it, and
/// every map pass whitens surfaces that face up by it.
/// Studio's overcast sky, 0..1: the far sky greyed to cloud cover.
/// The loaded map's roofs seen from above: the highest opaque world surface
/// over each texel, so weather (snow on the ground) stays off what is under
/// a roof.
pub mod roof_map {
    use std::sync::{Arc, Mutex};

    /// Texels on a side.
    pub const SIZE: usize = 512;
    /// A height of `NONE` means open (no surface over the texel).
    pub const NONE: u16 = 0;

    #[derive(Debug)]
    pub struct RoofMap {
        /// The map-space corner of texel (0, 0) (least x, least y).
        pub origin: [f32; 2],
        /// Map units a texel covers.
        pub texel: f32,
        /// `SIZE * SIZE` heights, row by row along x: `z + 32768` rounded
        /// up (so never `NONE` for a real surface), or `NONE`.
        pub heights: Vec<u16>,
        /// As `heights`, but `NONE` where the spot is outdoors though roofed
        /// (a porch, a carport): what the snow pass reads, so snow keeps
        /// off floors indoors only.
        pub snow: Vec<u16>,
    }

    impl RoofMap {
        /// True when a surface lies more than 48 units over `p`: the same
        /// test the snow pass makes (`mc_under_roof`).
        #[must_use]
        pub fn covers(&self, p: [f32; 3]) -> bool {
            let i = ((p[0] - self.origin[0]) / self.texel).floor();
            let j = ((p[1] - self.origin[1]) / self.texel).floor();
            if i < 0.0 || j < 0.0 || i >= SIZE as f32 || j >= SIZE as f32 {
                return false;
            }
            let h = self.heights[j as usize * SIZE + i as usize];
            h != NONE && p[2] < f32::from(h) - 32768.0 - 48.0
        }
    }

    static MAP: Mutex<Option<Arc<RoofMap>>> = Mutex::new(None);

    pub fn set(map: Option<RoofMap>) {
        if let Ok(mut slot) = MAP.lock() {
            *slot = map.map(Arc::new);
        }
    }

    #[must_use]
    pub fn get() -> Option<Arc<RoofMap>> {
        MAP.lock().ok().and_then(|slot| slot.clone())
    }
}

pub mod overcast {
    use std::sync::atomic::{AtomicU32, Ordering};

    static AMOUNT: AtomicU32 = AtomicU32::new(0);

    pub fn set(amount: f32) {
        AMOUNT.store(amount.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn get() -> f32 {
        f32::from_bits(AMOUNT.load(Ordering::Relaxed))
    }
}

pub mod ground_snow {
    use std::sync::atomic::{AtomicU32, Ordering};

    static AMOUNT: AtomicU32 = AtomicU32::new(0);

    pub fn set(amount: f32) {
        AMOUNT.store(amount.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn get() -> f32 {
        f32::from_bits(AMOUNT.load(Ordering::Relaxed))
    }
}
