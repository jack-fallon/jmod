use std::collections::BTreeSet;

use dxbc_sm5::wgsl::{ConstantRow, Shader, TextureDimension, TextureSlot};
use dxbc_sm5::{BindingKind, Reflection};
use fastfile_iw4::AssetType;

use crate::asset_graph::AssetRef;
use crate::material_catalog::{
    AssetPointerIdentity, AuthoredShader, AuthoredVertexDecl, MaterialCatalog, OwnedMaterialPass,
    OwnedShaderArgument, OwnedShaderRef, OwnedTechnique, OwnedTechniqueGraph, TechniqueSetFacts,
    TechniqueTable,
};
use crate::t5_code_remap::{self as t5, iw4_code_const_index, iw4_code_texture_index};
use crate::t5_tech_map::{IW4_TECHNIQUE_TYPE_COUNT, IW4_TECHNIQUE_TYPE_NAMES};

pub mod argument_type {
    pub const MATERIAL_VERTEX_CONST: u16 = 0;
    pub const LITERAL_VERTEX_CONST: u16 = 1;
    pub const MATERIAL_PIXEL_SAMPLER: u16 = 2;
    pub const CODE_VERTEX_CONST: u16 = 3;
    pub const CODE_PIXEL_SAMPLER: u16 = 4;
    pub const CODE_PIXEL_CONST: u16 = 5;
    pub const MATERIAL_PIXEL_CONST: u16 = 6;
    pub const LITERAL_PIXEL_CONST: u16 = 7;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct T6Argument {
    pub kind: u16,
    pub offset: u16,
    pub size: u8,
    pub buffer: u16,
    pub def: u32,
    pub literal: Option<[u32; 4]>,
}

#[derive(Clone, Debug)]
pub struct T6Pass {
    pub vertex_name: String,
    pub vertex: Vec<u8>,
    pub pixel_name: String,
    pub pixel: Vec<u8>,
    pub custom_sampler_flags: u8,
    pub arguments: Vec<T6Argument>,
    pub layer_routing: Vec<[u8; 2]>,
}

#[derive(Clone, Debug)]
pub struct T6Technique {
    pub flags: u16,
    pub passes: Vec<T6Pass>,
}

#[derive(Clone, Debug)]
pub struct T6TechniqueSet {
    pub name: String,
    pub world_vert_format: u8,
    pub techniques: Vec<Option<T6Technique>>,
}

pub const T6_TECHNIQUE_LIT: usize = 4;
pub const T6_TECHNIQUE_EMISSIVE: usize = 3;
pub const T6_TECHNIQUE_UNLIT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum T6Draw {
    Lit,
    Emissive,
}

impl T6Draw {
    pub fn technique_set_name(self, set: &str) -> String {
        match self {
            Self::Lit => set.to_owned(),
            Self::Emissive => format!("{set}$emissive"),
        }
    }
}

const T6_COLOUR_OUTPUT: u32 = 0x47ff_3fff;
const GFXS0_COLORWRITE_RGB: u32 = 0x0800_0000;
const GFXS1_DEPTHWRITE: u32 = 0x1;

pub const T6_TECHNIQUE_TYPE_NAMES: [&str; 36] = [
    "depth prepass",
    "build shadowmap depth",
    "unlit",
    "emissive",
    "lit",
    "lit sun",
    "lit sun shadow",
    "lit spot",
    "lit spot shadow",
    "lit spot square",
    "lit spot square shadow",
    "lit spot round",
    "lit spot round shadow",
    "lit omni",
    "lit omni shadow",
    "lit dlight glight",
    "lit sun dlight glight",
    "lit sun shadow dlight glight",
    "lit spot dlight glight",
    "lit spot shadow dlight glight",
    "lit spot square dlight glight",
    "lit spot square shadow dlight glight",
    "lit spot round dlight glight",
    "lit spot round shadow dlight glight",
    "lit omni dlight glight",
    "lit omni shadow dlight glight",
    "light spot",
    "light omni",
    "fakelight normal",
    "fakelight view",
    "sunlight preview",
    "case texture",
    "solid wireframe",
    "shaded wireframe",
    "debug bumpmap",
    "debug performance",
];

/// The T6 techniques, in preference order, that stand in for an IW4 slot
/// when the material draws as `draw`.
fn t6_draw_techniques_for_iw4_slot(draw: T6Draw, iw4: &str) -> Vec<usize> {
    match draw {
        T6Draw::Lit => t6_techniques_for_iw4_slot(iw4),
        T6Draw::Emissive if iw4.starts_with("depth") || iw4.starts_with("build") => Vec::new(),
        T6Draw::Emissive => vec![T6_TECHNIQUE_EMISSIVE, T6_TECHNIQUE_UNLIT],
    }
}

fn t6_techniques_for_iw4_slot(iw4: &str) -> Vec<usize> {
    let name = iw4.strip_suffix(" dfog").unwrap_or(iw4);
    let mut names = vec![name.to_owned()];
    if let Some(unshadowed) = name.strip_suffix(" shadow") {
        names.push(unshadowed.to_owned());
    }
    if name == "build shadowmap color" {
        names.push("build shadowmap depth".to_owned());
    }
    if name.starts_with("lit") && !name.contains("instanced") {
        names.push("lit".to_owned());
        names.extend(
            T6_TECHNIQUE_TYPE_NAMES
                .iter()
                .filter(|t6| t6.starts_with("lit"))
                .map(|t6| (*t6).to_owned()),
        );
    }
    names
        .iter()
        .filter_map(|name| T6_TECHNIQUE_TYPE_NAMES.iter().position(|t6| t6 == name))
        .collect()
}

pub const CODE_T6_HDR_CONTROL_0: u16 = 0x300;
pub const CODE_T6_HDR_CONTROL_1: u16 = 0x301;
pub const CODE_T6_SKY_COLOR_MULTIPLIER: u16 = 0x302;
pub const CODE_T6_FOG: [u16; 6] = [0x306, 0x307, 0x308, 0x309, 0x30a, 0x30b];
/// `gridLightingSH0..2`: the ambient SH T6 lights canopies (and scales
/// probe reflections) with; jmod feeds the map's outdoor grid average.
pub const CODE_T6_GRID_SH: [u16; 3] = [0x30c, 0x30d, 0x30e];
const T6_FOG_NAMES: [&str; 6] = [
    "fogColor",
    "fogConsts",
    "fogConsts2",
    "sunFogDir",
    "sunFogColor",
    "sunFog",
];
pub use render_material::CODE_T6_REFLECTION_SH;

/// The values BO2 sets for each gun's camo, which jmod keeps in that gun's
/// camo material instead; zero draws the gun plain.
/// `weaponParam2`: where a pattern sits (x, y), its scale and its strength.
pub const T6_CAMO_PATTERN_HASH: u32 = 0x7765_7032;
/// `weaponParam6` and `7`: how a whole-material camo tiles, and how much of
/// the gun's own shine and bumps it keeps.
pub const T6_CAMO_MATERIAL_HASHES: [u32; 2] = [0x7765_7036, 0x7765_7037];

enum EngineValue {
    Material(u32),
    Code(Option<u16>),
    Literal([f32; 4]),
}

fn engine_value(name: &str) -> EngineValue {
    use EngineValue::{Code, Literal};
    let code = |name| Code(iw4_code_const_index(name));
    let t5_light = |index| Code(t5::leftover_t5_code_bank(index));
    match name {
        "viewProjectionMatrix" => code("TRANSPOSE_VIEW_PROJECTION_MATRIX"),
        "projectionMatrix" => code("TRANSPOSE_PROJECTION_MATRIX"),
        "inverseViewMatrix" => code("INVERSE_TRANSPOSE_VIEW_MATRIX"),
        "inverseViewProjectionMatrix" => code("INVERSE_TRANSPOSE_VIEW_PROJECTION_MATRIX"),
        "shadowLookupMatrix" => code("TRANSPOSE_SHADOW_LOOKUP_MATRIX"),
        "worldOutdoorLookupMatrix" => code("TRANSPOSE_WORLD_OUTDOOR_LOOKUP_MATRIX"),
        "worldMatrix" => code("TRANSPOSE_WORLD_MATRIX0"),
        "worldViewMatrix" => code("TRANSPOSE_WORLD_VIEW_MATRIX0"),
        "worldViewProjectionMatrix" => code("TRANSPOSE_WORLD_VIEW_PROJECTION_MATRIX0"),
        "inverseWorldViewMatrix" => code("INVERSE_TRANSPOSE_WORLD_VIEW_MATRIX0"),
        "inverseTransposeWorldViewMatrix" => code("INVERSE_WORLD_VIEW_MATRIX0"),
        "inverseTransposeWorldMatrix" => code("INVERSE_WORLD_MATRIX0"),
        "sunPosition" | "lightPosition" => code("LIGHT_POSITION"),
        "sunDiffuse" | "lightDiffuse" => code("LIGHT_DIFFUSE"),
        "lightSpotDir" => Code(Some(render_material::CODE_T6_LIGHT_SPOT_DIR)),
        "lightSpotFactors" => Code(Some(render_material::CODE_T6_LIGHT_SPOT_FACTORS)),
        "lightAttenuation" => t5_light(t5::T5_CODE_LIGHT_ATTENUATION),
        "lightFallOffA" => Code(Some(render_material::CODE_T6_LIGHT_FALLOFF_A)),
        "lightFallOffB" => Code(Some(render_material::CODE_T6_LIGHT_FALLOFF_B)),
        "lightSpotMatrix0" => t5_light(t5::T5_CODE_LIGHT_SPOT_MATRIX0),
        "lightSpotMatrix1" => t5_light(t5::T5_CODE_LIGHT_SPOT_MATRIX1),
        "lightSpotMatrix2" => t5_light(t5::T5_CODE_LIGHT_SPOT_MATRIX2),
        "lightSpotMatrix3" => t5_light(t5::T5_CODE_LIGHT_SPOT_MATRIX3),
        "lightSpotAABB" => t5_light(t5::T5_CODE_LIGHT_SPOT_AABB),
        "lightConeControl1" => t5_light(t5::T5_CODE_LIGHT_CONE_CONTROL1),
        "lightConeControl2" => t5_light(t5::T5_CODE_LIGHT_CONE_CONTROL2),
        "lightSpotCookieSlideControl" => Code(Some(render_material::CODE_T6_LIGHT_SPOT_COOKIE_SLIDE)),
        "shadowmapSwitchPartition" => code("SHADOWMAP_SWITCH_PARTITION"),
        "sunShadowmapPixelSize" => code("SUN_SHADOWMAP_PIXEL_ADJUST"),
        "spotShadowmapPixelAdjust" => code("SPOT_SHADOWMAP_PIXEL_ADJUST"),
        "shadowmapPolygonOffset" => code("SHADOWMAP_POLYGON_OFFSET"),
        "zNear" => code("ZNEAR"),
        "materialColor" => code("MATERIAL_COLOR"),
        "renderTargetSize" => code("RENDER_TARGET_SIZE"),
        "gameTime" => code("GAMETIME"),
        "clipSpaceLookupScale" => code("CLIP_SPACE_LOOKUP_SCALE"),
        "clipSpaceLookupOffset" => code("CLIP_SPACE_LOOKUP_OFFSET"),
        "colorMatrixR" => code("COLOR_MATRIX_R"),
        "colorMatrixG" => code("COLOR_MATRIX_G"),
        "colorMatrixB" => code("COLOR_MATRIX_B"),
        "outdoorFeatherParms" => code("OUTDOOR_FEATHER_PARMS"),
        "particleCloudColor" => code("PARTICLE_CLOUD_COLOR"),
        "hdrControl0" => Code(Some(CODE_T6_HDR_CONTROL_0)),
        "hdrControl1" => Code(Some(CODE_T6_HDR_CONTROL_1)),
        "skyColorMultiplier" => Code(Some(CODE_T6_SKY_COLOR_MULTIPLIER)),
        "fogColor" | "fogConsts" | "fogConsts2" | "sunFogDir" | "sunFogColor" | "sunFog" => {
            Code(T6_FOG_NAMES
            .iter()
            .position(|fog| *fog == name)
            .map(|i| CODE_T6_FOG[i]))
        }
        "colorTint" | "lightHeroScale" | "occlusionAmount" => Literal([1.0; 4]),
        // Sway shaders normalise it; zero made swaying canopy leaves NaN.
        "windDirection" => Literal([1.0, 0.0, 0.0, 0.0]),
        "heroLightingR" => Literal([1.0, 0.0, 0.0, 0.0]),
        "heroLightingG" => Literal([0.0, 1.0, 0.0, 0.0]),
        "heroLightingB" => Literal([0.0, 0.0, 1.0, 0.0]),
        "weaponParam0" => Literal([0.0, 0.0, 0.0, 1.0]),
        "weaponParam2" => EngineValue::Material(T6_CAMO_PATTERN_HASH),
        "weaponParam6" => EngineValue::Material(T6_CAMO_MATERIAL_HASHES[0]),
        "weaponParam7" => EngineValue::Material(T6_CAMO_MATERIAL_HASHES[1]),
        "gridLightingCoordsAndVis" => Code(Some(render_material::CODE_T6_GRID_COORDS_AND_VIS)),
        "lightingLookupScale" => code("LIGHTING_LOOKUP_SCALE"),
        "reflectionLightingSH0" => Code(Some(CODE_T6_REFLECTION_SH[0])),
        "reflectionLightingSH1" => Code(Some(CODE_T6_REFLECTION_SH[1])),
        "reflectionLightingSH2" => Code(Some(CODE_T6_REFLECTION_SH[2])),
        "gridLightingSH0" => Code(Some(CODE_T6_GRID_SH[0])),
        "gridLightingSH1" => Code(Some(CODE_T6_GRID_SH[1])),
        "gridLightingSH2" => Code(Some(CODE_T6_GRID_SH[2])),
        _ => Literal([0.0; 4]),
    }
}

fn variable_at(reflection: &Reflection, row: ConstantRow) -> Option<(&str, u32)> {
    let binding = reflection
        .bindings
        .iter()
        .find(|b| b.kind == BindingKind::ConstantBuffer && b.bind_point == row.buffer)?;
    let buffer = reflection
        .constant_buffers
        .iter()
        .find(|buffer| buffer.name == binding.name)?;
    let at = row.row * 16;
    buffer
        .variables
        .iter()
        .find(|v| v.start_offset <= at && at < v.start_offset + v.size.max(1))
        .map(|v| (v.name.as_str(), v.start_offset / 16))
}

fn texture_name(reflection: &Reflection, texture: u32) -> Option<&str> {
    reflection
        .bindings
        .iter()
        .find(|b| b.kind == BindingKind::Texture && b.bind_point == texture)
        .map(|b| b.name.as_str())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Primitive,
    Object,
    Stable,
}

fn code_tier(index: u16) -> Tier {
    let world = iw4_code_const_index("WORLD_MATRIX0").unwrap_or(u16::MAX);
    let last = iw4_code_const_index("INVERSE_TRANSPOSE_WORLD_VIEW_PROJECTION_MATRIX2").unwrap_or(0);
    if (world..=last).contains(&index) {
        Tier::Primitive
    } else {
        Tier::Object
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Vertex,
    Pixel,
}

fn material_arguments_in_row(
    arguments: &[T6Argument],
    kind: u16,
    buffer: u32,
    row: u32,
) -> Vec<&T6Argument> {
    arguments
        .iter()
        .filter(|a| {
            a.kind == kind
                && u32::from(a.buffer) == buffer
                && u32::from(a.offset) / 16 <= row
                && row * 16 < u32::from(a.offset) + u32::from(a.size).max(1)
        })
        .collect()
}

/// How far an argument reaches: a value that starts a row owns all of it,
/// one packed further in only its own bytes.
fn covered_bytes(argument: &T6Argument) -> u32 {
    let size = u32::from(argument.size);
    if argument.offset % 16 == 0 { size.max(16) } else { size }
}

fn packed_row_hash(arguments: &[&T6Argument]) -> Option<u32> {
    const FNV_OFFSET: u32 = 0x811c_9dc5;
    const FNV_PRIME: u32 = 0x0100_0193;
    let packed = arguments.len() > 1 || arguments.iter().any(|a| a.offset % 16 != 0 || a.size < 16);
    packed.then(|| {
        arguments.iter().fold(FNV_OFFSET, |hash, a| {
            [a.def, u32::from(a.offset % 16)]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .fold(hash, |hash, byte| {
                    (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME)
                })
        })
    })
}

/// BO2's reflecting water marches its reflected ray across the resolved scene
/// (`rayDistance`) with the world to clip matrix, whose rows the game leaves in
/// `postFxControlC` to `F`. Left zero, the march divides nought by nought and
/// the water draws black.
fn screen_trace_row(name: &str, reflection: &Reflection) -> Option<u32> {
    let row = match name {
        "postFxControlC" => 0,
        "postFxControlD" => 1,
        "postFxControlE" => 2,
        "postFxControlF" => 3,
        _ => return None,
    };
    reflection
        .constant_buffers
        .iter()
        .flat_map(|buffer| &buffer.variables)
        .any(|v| v.name == "rayDistance")
        .then_some(row)
}

fn constant_argument(
    stage: Stage,
    destination: u16,
    row: ConstantRow,
    reflection: &Reflection,
    arguments: &[T6Argument],
    gaps: &mut BTreeSet<String>,
) -> (Tier, OwnedShaderArgument) {
    use argument_type as t;
    // JMOD_T6_ARGS=1: which shader variable each pixel constant register
    // holds (cb<buffer>_<row> in an JMOD_WGSL_DUMP), for reading T6 shading.
    if matches!(stage, Stage::Pixel) && std::env::var_os("JMOD_T6_ARGS").is_some() {
        diag::info!(
            World,
            "t6 args: c{destination} = cb{}[{}] {:?}",
            row.buffer,
            row.row,
            variable_at(reflection, row).map(|(name, _)| name)
        );
    }
    let (material_kind, literal_kind, code_kind) = match stage {
        Stage::Vertex => (
            t::MATERIAL_VERTEX_CONST,
            t::LITERAL_VERTEX_CONST,
            t::CODE_VERTEX_CONST,
        ),
        Stage::Pixel => (
            t::MATERIAL_PIXEL_CONST,
            t::LITERAL_PIXEL_CONST,
            t::CODE_PIXEL_CONST,
        ),
    };
    let covering = arguments.iter().find(|a| {
        [material_kind, literal_kind, code_kind].contains(&a.kind)
            && u32::from(a.buffer) == row.buffer
            && u32::from(a.offset) / 16 <= row.row
            && row.row * 16 < u32::from(a.offset) + covered_bytes(a)
    });
    match covering {
        Some(a) if a.kind == material_kind => {
            let in_row = material_arguments_in_row(arguments, material_kind, row.buffer, row.row);
            let name_hash = packed_row_hash(&in_row).unwrap_or(a.def);
            let argument = match stage {
                Stage::Vertex => OwnedShaderArgument::MaterialVertexConstant {
                    destination,
                    name_hash,
                },
                Stage::Pixel => OwnedShaderArgument::MaterialPixelConstant {
                    destination,
                    name_hash,
                },
            };
            return (Tier::Stable, argument);
        }
        Some(a) if a.kind == literal_kind => {
            return (
                Tier::Stable,
                literal_argument(stage, destination, a.literal),
            );
        }
        _ => {}
    }
    let Some((name, first)) = variable_at(reflection, row) else {
        gaps.insert(format!("cb{}[{}]", row.buffer, row.row));
        return (
            Tier::Stable,
            literal_argument(stage, destination, Some([0; 4])),
        );
    };
    let screen_trace = matches!(stage, Stage::Pixel)
        .then(|| screen_trace_row(name, reflection))
        .flatten();
    let (value, first) = match screen_trace {
        Some(matrix_row) => (
            EngineValue::Code(iw4_code_const_index("TRANSPOSE_WORLD_VIEW_PROJECTION_MATRIX0")),
            row.row - matrix_row,
        ),
        None => (engine_value(name), first),
    };
    match value {
        EngineValue::Material(name_hash) => (
            Tier::Stable,
            match stage {
                Stage::Vertex => OwnedShaderArgument::MaterialVertexConstant {
                    destination,
                    name_hash,
                },
                Stage::Pixel => OwnedShaderArgument::MaterialPixelConstant {
                    destination,
                    name_hash,
                },
            },
        ),
        EngineValue::Literal(value) => (
            Tier::Stable,
            literal_argument(stage, destination, Some(value.map(f32::to_bits))),
        ),
        EngineValue::Code(index) => {
            let Some(index) = index else {
                gaps.insert(format!("{name}: no runtime constant"));
                return (
                    Tier::Stable,
                    literal_argument(stage, destination, Some([0; 4])),
                );
            };
            let first_row = (row.row - first) as u8;
            let argument = match stage {
                Stage::Vertex => OwnedShaderArgument::CodeVertexConstant {
                    destination,
                    index,
                    first_row,
                    row_count: 1,
                },
                Stage::Pixel => OwnedShaderArgument::CodePixelConstant {
                    destination,
                    index,
                    first_row,
                    row_count: 1,
                },
            };
            (code_tier(index), argument)
        }
    }
}

fn literal_argument(
    stage: Stage,
    destination: u16,
    words: Option<[u32; 4]>,
) -> OwnedShaderArgument {
    match stage {
        Stage::Vertex => OwnedShaderArgument::LiteralVertexConstant { destination, words },
        Stage::Pixel => OwnedShaderArgument::LiteralPixelConstant { destination, words },
    }
}

fn sampler_argument(
    destination: u16,
    slot: TextureSlot,
    reflection: &Reflection,
    reads_znear: bool,
    arguments: &[T6Argument],
    gaps: &mut BTreeSet<String>,
) -> Option<(Tier, OwnedShaderArgument)> {
    use argument_type as t;
    let bound = arguments.iter().find(|a| {
        (a.kind == t::MATERIAL_PIXEL_SAMPLER || a.kind == t::CODE_PIXEL_SAMPLER)
            && u32::from(a.offset & 0xff) == slot.texture
    });
    if let Some(a) = bound.filter(|a| a.kind == t::MATERIAL_PIXEL_SAMPLER) {
        return Some((
            Tier::Stable,
            OwnedShaderArgument::MaterialPixelSampler {
                destination,
                name_hash: a.def,
            },
        ));
    }
    let name = texture_name(reflection, slot.texture).unwrap_or("");
    let lower = name.to_ascii_lowercase();
    let code = if lower.contains("reflectionprobe") {
        return None;
    } else if lower.contains("lightmapsampler") {
        return None;
    } else if lower.contains("modellighting") {
        "MODEL_LIGHTING"
    } else if lower.contains("shadowmap") && lower.contains("sun") {
        "SHADOWMAP_SUN"
    } else if lower.contains("shadowmap") {
        "SHADOWMAP_SPOT"
    } else if lower.contains("attenuation") {
        "LIGHT_ATTENUATION"
    } else if lower.contains("outdoor") {
        "OUTDOOR"
    } else if lower.contains("floatz") && !reads_znear {
        // jmod's FLOATZ is linear depth and only a pass with its own zNear
        // row can turn it into T6's zNear / depth. BO2's dynamic reticle
        // (holo, reflex, dual optic dots) has none: it discards where its
        // depth is below floatZ, so raw linear depth discarded every pixel.
        // Zero never discards; the ordinary depth test still hides the dot.
        // jmod has no code BLACK image, so this binds the material's black
        // floatZ stand-in (`t6_material` adds it to every floatZ reader).
        return Some((
            Tier::Stable,
            OwnedShaderArgument::MaterialPixelSampler {
                destination,
                name_hash: FLOAT_Z_HASH,
            },
        ));
    } else if lower.contains("floatz") {
        // Linear depth; the pass ABI turns it into T6's zNear / depth.
        "FLOATZ"
    } else if lower.contains("refractmap") {
        "RESOLVED_POST_SUN"
    } else {
        gaps.insert(format!("t{} {name}", slot.texture));
        // jmod's GPU side has no code WHITE image; a solid white material
        // texture stands in, as float Z does above.
        if slot.dimension == TextureDimension::D2 {
            return Some((
                Tier::Stable,
                OwnedShaderArgument::MaterialPixelSampler {
                    destination,
                    name_hash: CODE_WHITE_HASH,
                },
            ));
        }
        "BLACK"
    };
    let index = iw4_code_texture_index(code)?;
    Some((
        Tier::Object,
        OwnedShaderArgument::CodePixelSampler { destination, index },
    ))
}

/// A 2D sampler the code-texture names above do not place reads white.
fn reads_code_white(pass: &T6Pass) -> bool {
    let Ok(pixel) = Shader::parse(&pass.pixel) else {
        return false;
    };
    pixel.texture_slots().is_ok_and(|slots| {
        slots.iter().any(|slot| {
            let name = texture_name(&pixel.reflection, slot.texture)
                .unwrap_or("")
                .to_ascii_lowercase();
            slot.dimension == TextureDimension::D2
                && ![
                    "reflectionprobe",
                    "lightmapsampler",
                    "modellighting",
                    "shadowmap",
                    "attenuation",
                    "outdoor",
                    "floatz",
                    "refractmap",
                ]
                .iter()
                .any(|known| name.contains(known))
        })
    })
}

fn reads_float_z(pass: &T6Pass) -> bool {
    let Ok(pixel) = Shader::parse(&pass.pixel) else {
        return false;
    };
    pixel.texture_slots().is_ok_and(|slots| {
        slots.iter().any(|slot| {
            texture_name(&pixel.reflection, slot.texture)
                .is_some_and(|name| name.to_ascii_lowercase().contains("floatz"))
        })
    })
}

pub const T6_LAYER_WORLD_VERT_FORMAT: u8 = 8;

fn iw4_layer_source(t6: u8) -> Option<u8> {
    match t6 {
        6..=9 => Some(t6 - 1),
        _ => None,
    }
}

fn t6_vertex_decl(layer_routing: &[[u8; 2]]) -> AuthoredVertexDecl {
    let mut routing = [[0u8; 2]; asset_iw4::vertex_decl::ROUTING_COUNT];
    let base = [[0, 0], [1, 2], [2, 5], [3, 1], [4, 7], [2, 6]];
    let layer = layer_routing
        .iter()
        .filter_map(|&[source, dest]| Some([iw4_layer_source(source)?, dest]));
    let mut stream_count = 0;
    for (slot, pair) in routing.iter_mut().zip(base.into_iter().chain(layer)) {
        *slot = pair;
        stream_count += 1;
    }
    AuthoredVertexDecl {
        family: crate::VertexLayoutFamily::T6,
        name: AssetRef::Real(if layer_routing.is_empty() {
            "$t6_packed_vertex".to_owned()
        } else {
            format!("$t6_packed_vertex{layer_routing:?}")
        }),
        stream_count,
        has_optional_source: 0,
        routing,
    }
}

impl MaterialCatalog {
    fn t6_pass(
        &mut self,
        pass: &T6Pass,
        pass_index: u8,
        vertex_decl: usize,
        gaps: &mut BTreeSet<String>,
        namespace: crate::AssetNamespace,
    ) -> Result<OwnedMaterialPass, String> {
        let vertex =
            Shader::parse(&pass.vertex).map_err(|e| format!("{}: {e}", pass.vertex_name))?;
        let pixel = Shader::parse(&pass.pixel).map_err(|e| format!("{}: {e}", pass.pixel_name))?;
        let rows = |shader: &Shader| -> Result<Vec<ConstantRow>, String> {
            Ok(shader
                .constant_rows()
                .map_err(|e| e.to_string())?
                .into_iter()
                .collect())
        };
        let mut arguments = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &vertex), (Stage::Pixel, &pixel)] {
            for (destination, row) in (0u16..).zip(rows(shader)?) {
                arguments.push(constant_argument(
                    stage,
                    destination,
                    row,
                    &shader.reflection,
                    &pass.arguments,
                    gaps,
                ));
            }
        }
        let reads_znear = pixel_reads_znear(&pixel)?;
        let mut slots = vertex.texture_slots().map_err(|e| e.to_string())?;
        slots.extend(pixel.texture_slots().map_err(|e| e.to_string())?);
        for (destination, slot) in (0u16..).zip(slots) {
            arguments.extend(sampler_argument(
                destination,
                slot,
                &pixel.reflection,
                reads_znear,
                &pass.arguments,
                gaps,
            ));
        }
        arguments.sort_by_key(|(tier, _)| *tier);
        let count = |tier| arguments.iter().filter(|(t, _)| *t == tier).count() as u8;
        let (per_prim, per_obj, stable) = (
            count(Tier::Primitive),
            count(Tier::Object),
            count(Tier::Stable),
        );
        let shader_ref =
            |this: &mut Self, name: &str, kind, program: &[u8], tag: u32| OwnedShaderRef {
                pointer_identity: AssetPointerIdentity {
                    block: u8::MAX,
                    offset: tag,
                },
                shader: Some(this.link_shader(AuthoredShader {
                    namespace,
                    name: AssetRef::Real(name.to_owned()),
                    kind,
                    program: program.to_vec(),
                })),
            };
        Ok(OwnedMaterialPass {
            pass_index,
            vertex_decl_identity: AssetPointerIdentity {
                block: u8::MAX,
                offset: vertex_decl as u32,
            },
            vertex_decl: Some(vertex_decl),
            vertex_shader: shader_ref(
                self,
                &pass.vertex_name,
                AssetType::VertexShader,
                &pass.vertex,
                0,
            ),
            pixel_shader: shader_ref(
                self,
                &pass.pixel_name,
                AssetType::PixelShader,
                &pass.pixel,
                1,
            ),
            per_prim_arg_count: per_prim,
            per_obj_arg_count: per_obj,
            stable_arg_count: stable,
            custom_sampler_flags: 0,
            t5_custom_sampler_flags: pass.custom_sampler_flags,
            arguments: arguments
                .into_iter()
                .map(|(_, argument)| argument)
                .collect(),
            arguments_truncated: false,
        })
    }

    pub fn link_t6_technique_set(
        &mut self,
        set: &T6TechniqueSet,
        draw: T6Draw,
        report: &mut Vec<String>,
    ) -> usize {
        let namespace = crate::AssetNamespace::T6;
        let layered = set.world_vert_format != 0;
        let mut gaps = BTreeSet::new();
        let mut slots = vec![None; IW4_TECHNIQUE_TYPE_COUNT];
        let mut table = TechniqueTable::default();
        for (iw4_slot, iw4_name) in IW4_TECHNIQUE_TYPE_NAMES.iter().enumerate() {
            let candidates = t6_draw_techniques_for_iw4_slot(draw, iw4_name);
            let Some(technique) = candidates
                .into_iter()
                .find_map(|t6| set.techniques.get(t6)?.as_ref())
            else {
                continue;
            };
            let passes: Result<Vec<_>, String> = (0u8..)
                .zip(&technique.passes)
                .map(|(index, pass)| {
                    let layer_routing = if layered {
                        &pass.layer_routing[..]
                    } else {
                        &[]
                    };
                    let vertex_decl = self.link_vertex_decl(t6_vertex_decl(layer_routing));
                    self.t6_pass(pass, index, vertex_decl, &mut gaps, namespace)
                })
                .collect();
            match passes {
                Ok(passes) => {
                    table.slots |= 1 << iw4_slot;
                    table.scanned |= 1 << iw4_slot;
                    table.pass_count_by_slot[iw4_slot] = passes.len() as u8;
                    table.max_pass_count = table.max_pass_count.max(passes.len() as u16);
                    slots[iw4_slot] = Some(OwnedTechnique {
                        flags: if layered {
                            asset_iw4::vertex_decl::TECHNIQUE_FLAG_VERTEX_TYPE_FROM_SURFACE
                        } else {
                            0
                        },
                        passes,
                        body_scanned: true,
                    });
                }
                Err(error) => report.push(format!("t6 techset {} {iw4_name}: {error}", set.name)),
            }
        }
        report.push(format!(
            "t6 techset {}: T6 techniques {:?}, IW4 slots filled {}",
            set.name,
            set.techniques
                .iter()
                .enumerate()
                .filter(|(_, t)| t.is_some())
                .map(|(i, _)| T6_TECHNIQUE_TYPE_NAMES.get(i).copied().unwrap_or("?"))
                .collect::<Vec<_>>(),
            table.slots.count_ones()
        ));
        if !gaps.is_empty() {
            report.push(format!(
                "t6 techset {}: no IW4 source for {:?}",
                set.name, gaps
            ));
        }
        table.model_lighting_const =
            Some(crate::material_catalog::graph_slots_bind_model_lighting_const(&slots));
        table.graph = Some(OwnedTechniqueGraph {
            slots,
            rows_truncated: 0,
            arguments_truncated: 0,
        });
        self.link_techset(TechniqueSetFacts {
            namespace,
            name: AssetRef::Real(draw.technique_set_name(&set.name)),
            table: Some(table),
            world_vert_format: if layered {
                T6_LAYER_WORLD_VERT_FORMAT
            } else {
                0
            },
            ..Default::default()
        })
    }
}

const COLOR_MAP_HASHES: [u32; 3] = [0xa0ab_1041, 0xf039_ec2d, 0xb607_c0fe];
const NORMAL_MAP_HASH: u32 = 0x59d3_0d0f;
const ARM_NORMAL_MAP_HASH: u32 = 0x942c_bff0;
const SPECULAR_MAP_HASH: u32 = 0x34ec_ccb3;
const FLOAT_Z_HASH: u32 = 0x666c_745a;
const CODE_WHITE_HASH: u32 = 0x7768_6974;
const ARM_SPECULAR_MAP_HASH: u32 = 0x8c29_7e80;

fn sampler_aliases(hash: u32) -> &'static [u32] {
    const NORMAL: [u32; 2] = [NORMAL_MAP_HASH, ARM_NORMAL_MAP_HASH];
    const SPECULAR: [u32; 2] = [SPECULAR_MAP_HASH, ARM_SPECULAR_MAP_HASH];
    [&COLOR_MAP_HASHES[..], &NORMAL[..], &SPECULAR[..]]
        .into_iter()
        .find(|group| group.contains(&hash))
        .unwrap_or(&[])
}

const OCCLUSION_AMOUNT_HASH: u32 = 0x9027_e5c1;
const T6_SPECULAR_SCALE: f32 = 0.5;

#[derive(Clone, Debug)]
pub struct T6Texture {
    pub name_hash: u32,
    pub sampler_state: u8,
    pub semantic: u8,
    pub image: String,
    pub texels: std::sync::Arc<crate::Picture>,
}

impl MaterialCatalog {
    #[allow(clippy::too_many_arguments)]
    pub fn t6_material(
        &mut self,
        donor: usize,
        name: &str,
        set: &T6TechniqueSet,
        textures: &[T6Texture],
        constants: Vec<crate::MaterialConstant>,
        lit_state: Option<u32>,
        draw: T6Draw,
    ) -> Option<usize> {
        let technique_set = draw.technique_set_name(&set.name);
        let technique_set = technique_set.as_str();
        let sampled: BTreeSet<u32> = set
            .techniques
            .iter()
            .flatten()
            .flat_map(|technique| &technique.passes)
            .flat_map(|pass| &pass.arguments)
            .filter(|a| a.kind == argument_type::MATERIAL_PIXEL_SAMPLER)
            .map(|a| a.def)
            .chain(
                set.techniques
                    .iter()
                    .flatten()
                    .flat_map(|technique| &technique.passes)
                    .any(reads_float_z)
                    .then_some(FLOAT_Z_HASH),
            )
            .chain(
                set.techniques
                    .iter()
                    .flatten()
                    .flat_map(|technique| &technique.passes)
                    .any(reads_code_white)
                    .then_some(CODE_WHITE_HASH),
            )
            .collect();
        let defaults: Vec<T6Texture> = sampled
            .into_iter()
            .filter(|hash| !textures.iter().any(|t| t.name_hash == *hash))
            .map(|hash| {
                if let Some(texture) = sampler_aliases(hash)
                    .iter()
                    .find_map(|alias| textures.iter().find(|t| t.name_hash == *alias))
                {
                    return T6Texture {
                        name_hash: hash,
                        ..texture.clone()
                    };
                }
                let (image, rgba) = match hash {
                    NORMAL_MAP_HASH | ARM_NORMAL_MAP_HASH => {
                        ("$t6_flat_normal", [128, 128, 255, 255])
                    }
                    SPECULAR_MAP_HASH | ARM_SPECULAR_MAP_HASH | FLOAT_Z_HASH => {
                        ("$t6_black", [0, 0, 0, 0])
                    }
                    _ => ("$t6_white", [255; 4]),
                };
                T6Texture {
                    name_hash: hash,
                    sampler_state: 0x12,
                    semantic: crate::TS_2D,
                    image: image.to_owned(),
                    texels: std::sync::Arc::new(crate::solid_texture(rgba, false).into()),
                }
            })
            .collect();
        let textures: Vec<&T6Texture> = textures.iter().chain(&defaults).collect();
        let mut constants = constants;
        for constant in &mut constants {
            if constant.name_hash == OCCLUSION_AMOUNT_HASH {
                constant.literal[0] *= T6_SPECULAR_SCALE;
                constant.literal[1] *= T6_SPECULAR_SCALE;
            }
        }
        for pass in set
            .techniques
            .iter()
            .flatten()
            .flat_map(|technique| &technique.passes)
        {
            for kind in [
                argument_type::MATERIAL_VERTEX_CONST,
                argument_type::MATERIAL_PIXEL_CONST,
            ] {
                let rows: BTreeSet<(u32, u32)> = pass
                    .arguments
                    .iter()
                    .filter(|a| a.kind == kind)
                    .map(|a| (u32::from(a.buffer), u32::from(a.offset) / 16))
                    .collect();
                for (buffer, row) in rows {
                    let in_row = material_arguments_in_row(&pass.arguments, kind, buffer, row);
                    let Some(hash) = packed_row_hash(&in_row) else {
                        continue;
                    };
                    if constants.iter().any(|c| c.name_hash == hash) {
                        continue;
                    }
                    let mut literal = [0.0f32; 4];
                    for a in &in_row {
                        let Some(source) = constants.iter().find(|c| c.name_hash == a.def) else {
                            continue;
                        };
                        let first = (usize::from(a.offset) % 16) / 4;
                        let count = usize::from(a.size).div_ceil(4).clamp(1, 4 - first);
                        literal[first..first + count].copy_from_slice(&source.literal[..count]);
                    }
                    constants.push(crate::MaterialConstant {
                        name_hash: hash,
                        name: *b"t6_packed\0\0\0",
                        literal,
                    });
                }
            }
        }
        constants.extend(
            [T6_CAMO_PATTERN_HASH].into_iter().chain(T6_CAMO_MATERIAL_HASHES).map(|name_hash| {
                crate::MaterialConstant {
                    name_hash,
                    name: *b"weaponParam\0",
                    literal: [0.0; 4],
                }
            }),
        );
        let mut material = self.materials.get(donor)?.clone();
        material.name = AssetRef::Real(name.to_owned());
        material.namespace = crate::AssetNamespace::T6;
        material.technique_set = AssetRef::Real(technique_set.to_owned());
        material.technique_set_edge = Default::default();
        material.technique_table = None;
        material.constants = constants;
        if draw == T6Draw::Emissive {
            material.sort_key = material.sort_key.saturating_add(1);
        }
        if let Some(lit) = lit_state {
            let blends = !matches!((lit >> 4) & 0xf, 0 | 1);
            for bits in &mut material.state_bits {
                bits[0] = (bits[0] & !T6_COLOUR_OUTPUT) | (lit & T6_COLOUR_OUTPUT);
                if blends {
                    bits[1] &= !GFXS1_DEPTHWRITE;
                }
            }
        }
        let namespace = material.namespace;
        material.textures = textures
            .into_iter()
            .map(|texture| {
                let texels = &texture.texels;
                let image = self.link_image(crate::AuthoredImage {
                    namespace,
                    name: AssetRef::Real(texture.image.clone()),
                    map_type: 3,
                    semantic: texture.semantic,
                    category: 0,
                    use_srgb_reads: false,
                    width: texels.width() as u16,
                    height: texels.height() as u16,
                    depth: 1,
                    level_count: texels.descriptor().mip_level_count as u8,
                    format: 0,
                    payload: std::sync::Arc::new(Vec::new()),
                    decoded: Some(texels.clone()),
                    common_owned: false,
                    decoded_variant: None,
                    decoded_by: None,
                    pending_decode: None,
                });
                crate::MaterialTextureBinding {
                    name_hash: texture.name_hash,
                    name_start: 0,
                    name_end: 0,
                    sampler_state: texture.sampler_state,
                    semantic: texture.semantic,
                    image: Some(image),
                }
            })
            .collect();
        Some(self.link_material(material))
    }
}

/// The IW4 slot's state-bits entry, picked from the same T6 techniques
/// [`MaterialCatalog::link_t6_technique_set`] fills that slot with for `draw`.
pub fn remap_t6_state_bits_entry(
    entries: &[u8; 36],
    states: &mut Vec<[u32; 2]>,
    draw: T6Draw,
) -> [u8; asset_iw4::size::TECHNIQUE_SLOT_COUNT] {
    let mut mapped = [0xff; asset_iw4::size::TECHNIQUE_SLOT_COUNT];
    for (index, name) in IW4_TECHNIQUE_TYPE_NAMES.iter().enumerate() {
        if let Some(entry) = t6_draw_techniques_for_iw4_slot(draw, name)
            .into_iter()
            .filter_map(|slot| entries.get(slot))
            .find(|&&entry| entry != 0xff)
        {
            mapped[index] = *entry;
        }
    }
    let caster = IW4_TECHNIQUE_TYPE_NAMES
        .iter()
        .position(|name| *name == "build shadowmap color")
        .unwrap();
    if let (Some(&[bits, more]), Ok(entry)) = (
        states.get(usize::from(mapped[caster])),
        u8::try_from(states.len()),
    ) && entry != 0xff
    {
        states.push([bits | GFXS0_COLORWRITE_RGB, more]);
        mapped[caster] = entry;
    }
    mapped
}

/// The pixel stage reads T6's `zNear` constant.
fn pixel_reads_znear(pixel: &Shader) -> Result<bool, String> {
    Ok(pixel
        .constant_rows()
        .map_err(|e| e.to_string())?
        .into_iter()
        .any(|row| variable_at(&pixel.reflection, row).is_some_and(|(name, _)| name == "zNear")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_packed_into_a_row_does_not_reach_the_next() {
        let packed = |offset, size| T6Argument {
            kind: argument_type::MATERIAL_PIXEL_CONST,
            offset,
            size,
            buffer: 2,
            def: 0,
            literal: None,
        };
        // Diamond's sparkle wash ends row 7; its tint is row 8.
        assert_eq!(covered_bytes(&packed(120, 4)), 4);
        assert_eq!(covered_bytes(&packed(128, 4)), 16);
        assert_eq!(covered_bytes(&packed(0, 64)), 64);
    }
}
