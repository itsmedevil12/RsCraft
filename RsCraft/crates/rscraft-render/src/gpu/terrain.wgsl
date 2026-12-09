// RsCraft terrain: one texture atlas, nearest sampling, per-face light.
//
// Each vertex carries a block position, an atlas UV, a colour that already holds
// the face shade and the block tint (grass/foliage), and the face's sky/block
// light. The fragment shader multiplies them and alpha-tests, which is 1.8's
// "fast" graphics for cut-out textures (leaves, grass overlay). Sky light is
// scaled by the debug time-of-day uniform; block light is not. No blending: a
// transparent texel is discarded so it never writes depth.

struct Globals {
    view_proj: mat4x4<f32>,
    // x = daylight scale (1 noon, 0 night).
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

// 1 when the render target is an sRGB format, whose stored values are linear.
// The atlas and the vertex colours are sRGB bytes, so they have to be decoded or
// the result is double-encoded and washed out.
override srgb_target: f32 = 0.0;

struct VsOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) light: vec2<f32>,
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// Matches rscraft_render::mesh::Vertex (28 bytes):
//   @location(0) pos:   [f32; 3]  (Float32x3, offset 0)
//   @location(1) uv:    [f32; 2]  (Float32x2, offset 12)
//   @location(2) color: [u8; 4]   (Unorm8x4, offset 20)
//   @location(3) light: [u8; 2]   (Unorm8x2, offset 24)
@vertex
fn vs_terrain(
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) light: vec2<f32>,
) -> VsOut {
    var out: VsOut;
    out.clip_position = globals.view_proj * vec4<f32>(pos, 1.0);
    out.uv = uv;
    out.color = color;
    // Unorm8x2 stores 0..=255 as 0..=1, but the mesher writes the 4-bit
    // 0..=15 value, so scale it back: 15 * 17 / 255 = 1.
    out.light = light * 17.0;
    return out;
}

@fragment
fn fs_terrain(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(atlas, atlas_sampler, in.uv);
    // Alpha test: cut-out leaves and the grass side overlay. The white fallback
    // sprite is opaque, so flat-coloured faces always survive.
    if tex.a * in.color.a < 0.5 {
        discard;
    }
    // 1.8's light curve, flattened: a face with no light keeps a little
    // ambient so shape stays readable, full light is unchanged.
    // `vs_terrain` already scaled both components to 0..=1 (15 * 17 / 255),
    // so they must not be divided by 15 again.
    let sky_scale = mix(0.2, 1.0, globals.params.x);
    let level = max(in.light.x * sky_scale, in.light.y);
    let brightness = 0.15 + 0.85 * level;
    var rgb = tex.rgb * in.color.rgb * brightness;
    if srgb_target > 0.5 {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
