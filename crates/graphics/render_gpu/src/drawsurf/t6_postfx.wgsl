@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var linear_clamp: sampler;
@group(0) @binding(2) var bloom: texture_2d<f32>;
@group(0) @binding(3) var wide_bloom: texture_2d<f32>;
@group(1) @binding(0) var<uniform> film: array<vec4<f32>, 23>;

#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

const LUMA: vec3<f32> = vec3<f32>(0.212585, 0.715195, 0.072220);

fn shoulder(value: vec3<f32>) -> vec3<f32> {
    let compressed = 1.0 - 0.25 * exp(-4.0 * max(value - 0.75, vec3<f32>(0.0)));
    return select(value, compressed, value > vec3<f32>(0.75));
}

fn color_grade(encoded: vec3<f32>) -> vec3<f32> {
    // The native LUT grades in squared color, choosing shadow, midtone and
    // highlight weights from the input luma and the map's four range ramps.
    let blend = film[13].rgb;
    if all(blend == vec3<f32>(0.0)) {
        return encoded;
    }
    let luma = dot(encoded, LUMA);
    let t = clamp((vec4<f32>(luma) - film[0]) / max(film[1] - film[0], vec4<f32>(0.0001)), vec4<f32>(0.0), vec4<f32>(1.0));
    let ramps = vec3<f32>(1.0 - t.x, t.z * (1.0 - t.w), t.y);
    let weights = ramps * ramps * (3.0 - 2.0 * ramps);
    let total = dot(weights, vec3<f32>(1.0));
    if total <= 0.0 {
        return encoded;
    }
    let linear = encoded * encoded;
    let rgba = vec4<f32>(linear, 1.0);
    let shadows = vec3<f32>(dot(rgba, film[2]), dot(rgba, film[3]), dot(rgba, film[4]));
    let midtones = vec3<f32>(dot(rgba, film[5]), dot(rgba, film[6]), dot(rgba, film[7]));
    let highlights = vec3<f32>(dot(rgba, film[8]), dot(rgba, film[9]), dot(rgba, film[10]));
    let graded = (shadows * weights.x + midtones * weights.y + highlights * weights.z) / total;
    let gamma = pow(clamp(graded, vec3<f32>(0.0), vec3<f32>(1.0)), max(film[11].rgb, vec3<f32>(0.0001)));
    let gray = vec3<f32>(dot(gamma, film[12].rgb));
    let saturated = mix(gray, gamma, film[12].w);
    return sqrt(clamp(mix(linear, saturated, blend), vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn box_sample(uv: vec2<f32>) -> vec4<f32> {
    let offset = 1.0 / vec2<f32>(textureDimensions(scene));
    let a = textureSample(scene, linear_clamp, uv - offset);
    let b = textureSample(scene, linear_clamp, uv + vec2<f32>(offset.x, -offset.y));
    let c = textureSample(scene, linear_clamp, uv + vec2<f32>(-offset.x, offset.y));
    let d = textureSample(scene, linear_clamp, uv + offset);
    return (a + b + c + d) * 0.25;
}

// `hdr_bloom_downsample`: what each map's vision file lets bloom. Colour and
// luma have thresholds of their own (`vc_RGBH.w`, `vc_YH.w`) and reach full
// strength `vc_RGBL.w` and `vc_YL.w` above them. How the engine packs those
// four is inferred from the shipped values; the arithmetic is the shader's.
@fragment
fn bloom_downsample(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let encoded = box_sample(in.uv).rgb;
    let radiance = 4.0 * encoded * encoded;
    let luma = dot(radiance, LUMA);
    let start = vec4<f32>(vec3<f32>(film[14].w), film[16].w);
    let range = vec4<f32>(vec3<f32>(film[15].w), film[17].w);
    let t = clamp((vec4<f32>(luma) - start) / max(range, vec4<f32>(0.0001)), vec4<f32>(0.0), vec4<f32>(1.0));
    let bright = vec4<f32>(radiance, luma) * t * t * (3.0 - 2.0 * t);
    let levels = clamp((bright - film[18]) / max(film[19] - film[18], vec4<f32>(0.0001)), vec4<f32>(0.0), vec4<f32>(1.0));
    let curved = pow(levels, 1.0 / max(film[20], vec4<f32>(0.0001)));
    return mix(film[21], film[22], curved);
}

@fragment
fn bloom_reduce(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return box_sample(in.uv);
}

fn blur(uv: vec2<f32>, axis: vec2<f32>) -> vec4<f32> {
    let step = axis / vec2<f32>(textureDimensions(scene));
    return 0.4921875 * textureSample(scene, linear_clamp, uv)
        + 0.234375 * (textureSample(scene, linear_clamp, uv - step)
                     + textureSample(scene, linear_clamp, uv + step))
        + 0.01953125 * (textureSample(scene, linear_clamp, uv - 2.0 * step)
                       + textureSample(scene, linear_clamp, uv + 2.0 * step));
}

@fragment
fn bloom_blur_x(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn bloom_blur_y(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(0.0, 1.0));
}

fn smooth_bloom(uv: vec2<f32>) -> vec4<f32> {
    // The high-quality combine uses a cubic B-spline. Pair neighboring
    // weights so four bilinear samples evaluate the sixteen taps.
    let size = vec2<f32>(textureDimensions(bloom));
    let pos = uv * size - 0.5;
    let base = floor(pos);
    let f = fract(pos);
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - 3.0 * f + 3.0 * f2 - f3) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w2 = (1.0 + 3.0 * f + 3.0 * f2 - 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let weight = w0 + w1;
    let a = (base - 0.5 + w1 / weight) / size;
    let b = (base + 1.5 + w3 / (w2 + w3)) / size;
    let top = mix(textureSample(bloom, linear_clamp, vec2<f32>(b.x, a.y)),
                  textureSample(bloom, linear_clamp, a), weight.x);
    let bottom = mix(textureSample(bloom, linear_clamp, b),
                     textureSample(bloom, linear_clamp, vec2<f32>(a.x, b.y)), weight.x);
    return mix(bottom, top, weight.y);
}

@fragment
fn display(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let value = 2.0 * textureLoad(scene, vec2<i32>(position.xy), 0).rgb;
    return vec4<f32>(color_grade(shoulder(value)), 1.0);
}

// `hdr_bloom_combine_hilo`, then `hdr_bloom_apply_hq`.
@fragment
fn display_with_bloom(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let value = textureLoad(scene, vec2<i32>(in.position.xy), 0).rgb;
    let near = smooth_bloom(in.uv);
    let wide = textureSample(wide_bloom, linear_clamp, in.uv);
    let glow = near.rgb * film[14].rgb + wide.rgb * film[15].rgb
        + near.a * film[16].rgb + wide.a * film[17].rgb;
    return vec4<f32>(color_grade(shoulder(sqrt(4.0 * value * value + glow))), 1.0);
}
