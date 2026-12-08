// RsCraft's screen-space UI: flat, translucent shapes for the touch controls.
//
// Positions arrive already in normalised device coordinates, so there is no
// matrix here at all. The pass has no depth attachment, which is what makes the
// controls draw over the world.

struct VsOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_ui(
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
) -> VsOut {
    var out: VsOut;
    out.clip_position = vec4<f32>(pos, 0.0, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_ui(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
