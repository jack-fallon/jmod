// See-through portals: the scene behind the other portal (rendered on
// alternate frames into `view`), shown wherever the camera's ray through a
// pixel meets the portal's oval. Drawn full screen over the scene image.
#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#ifdef SRGB_OUTPUT
#import bevy_render::color_operations::linear_to_srgb
#endif

struct PortalViewParams {
    // The camera the scene image was drawn with (IW4 units).
    eye: vec4<f32>,
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // x: tan of half the horizontal fov, y: vertical, z: 1 when shown.
    lens: vec4<f32>,
    // The portal: centre, its right, up and outward normal, and its half
    // width and height in `size`.
    origin: vec4<f32>,
    p_right: vec4<f32>,
    p_up: vec4<f32>,
    p_normal: vec4<f32>,
    size: vec4<f32>,
};

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> p: PortalViewParams;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var view_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var view_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    if (p.lens.z < 0.5) {
        discard;
    }
    let ndc = vec2<f32>(mesh.uv.x * 2.0 - 1.0, 1.0 - mesh.uv.y * 2.0);
    let dir = normalize(p.forward.xyz + p.right.xyz * (ndc.x * p.lens.x) + p.up.xyz * (ndc.y * p.lens.y));
    let facing = dot(dir, p.p_normal.xyz);
    // Only from in front of the portal.
    if (facing >= -1e-4) {
        discard;
    }
    let t = dot(p.origin.xyz - p.eye.xyz, p.p_normal.xyz) / facing;
    if (t <= 0.0) {
        discard;
    }
    let local = p.eye.xyz + dir * t - p.origin.xyz;
    let x = dot(local, p.p_right.xyz) / p.size.x;
    let y = dot(local, p.p_up.xyz) / p.size.y;
    if (x * x + y * y > 1.0) {
        discard;
    }
    var colour = textureSample(view_texture, view_sampler, mesh.uv);
    colour.a = 1.0;
#ifdef SRGB_OUTPUT
    colour = vec4<f32>(linear_to_srgb(colour.rgb), 1.0);
#endif
    return colour;
}
