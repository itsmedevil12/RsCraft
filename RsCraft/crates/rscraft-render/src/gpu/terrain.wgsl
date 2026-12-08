// RsCraft terrain: one texture atlas, nearest sampling, no lighting pass.
//
// Each vertex carries a block position, an atlas UV and a colour that already
// holds the face shade and the block tint (grass/foliage). The fragment shader
// multiplies them and alpha-tests, which is 1.8's "fast" graphics for cut-out
// textures (leaves, grass overlay). No blending: a transparent texel is
// discarded so it never writes depth.

struct Globals {
    view_proj: mat4x4<f32>,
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
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// Matches rscraft_render::mesh::Vertex (24 bytes):
//   @location(0) pos:   [f32; 3]  (Float32x3, offset 0)
//   @location(1) uv:    [f32; 2]  (Float32x2, offset 12)
//   @location(2) color: [u8; 4]   (Unorm8x4, offset 20)
@vertex
fn vs_terrain(
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VsOut {
    var out: VsOut;
    out.clip_position = globals.view_proj * vec4<f32>(pos, 1.0);
    out.uv = uv;
    out.color = color;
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
    var rgb = tex.rgb * in.color.rgb;
    if srgb_target > 0.5 {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
