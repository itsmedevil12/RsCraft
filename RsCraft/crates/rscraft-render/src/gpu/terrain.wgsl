// RsCraft terrain: flat colours, no textures, no lighting pass.
//
// The vertex buffer holds 12-byte vertices: an integer block position and a
// colour whose brightness is already the face shade. The shader's whole job is
// a matrix multiply, plus one colour-space correction.

struct Globals {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

// 1 when the render target is an sRGB format, whose stored values are linear.
// The palette is sRGB bytes, so they have to be decoded or the result is
// double-encoded and washed out.
override srgb_target: f32 = 0.0;

struct VsOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// Matches rscraft_render::mesh::Vertex:
//   @location(0) pos:   [i16; 4]  (Sint16x4, offset 0)
//   @location(1) color: [u8; 4]   (Unorm8x4, offset 8)
@vertex
fn vs_terrain(
    @location(0) pos: vec4<i32>,
    @location(1) color: vec4<f32>,
) -> VsOut {
    var out: VsOut;
    out.clip_position = globals.view_proj * vec4<f32>(vec3<f32>(pos.xyz), 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_terrain(in: VsOut) -> @location(0) vec4<f32> {
    var rgb = in.color.rgb;
    if srgb_target > 0.5 {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, in.color.a);
}
