struct Uniforms {
    screen_size: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@location(0) pos_px: vec2<f32>) -> VertexOutput {
    var out: VertexOutput;

    // Convert pixels → 0..1
    let normalized = pos_px / uniforms.screen_size;

    // Convert 0..1 → -1..1 (and flip Y axis)
    let ndc = vec2<f32>(
        normalized.x * 2.0 - 1.0,
        1.0 - normalized.y * 2.0
    );

    out.position = vec4<f32>(ndc, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.0, 0.0, 1.0); // red square
}
