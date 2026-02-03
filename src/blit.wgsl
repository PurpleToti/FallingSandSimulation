struct Uniforms {
    screen_size: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

// vertex shader
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    // Fullscreen triangle
    let x = f32((vertex_index << 1u) & 2u);
    let y = f32(vertex_index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

// fragment shader
@group(0) @binding(1) var texture: texture_2d<u32>;  // u32 instead of f32

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let grid_size = textureDimensions(texture);
    let screen_size = vec2<f32>(uniforms.screen_size.x, uniforms.screen_size.y);

    // Map screen coordinates to grid coordinates
    let uv = pos.xy / screen_size;
    let grid_coords = vec2<i32>(uv * vec2<f32>(grid_size));
    let clamped = clamp(grid_coords, vec2<i32>(0), vec2<i32>(grid_size) - 1);
    let packed_color = textureLoad(texture, clamped, 0).r;

    // Unpack
    let r = f32((packed_color >> 0u) & 0xFFu) / 255.0;
    let g = f32((packed_color >> 8u) & 0xFFu) / 255.0;
    let b = f32((packed_color >> 16u) & 0xFFu) / 255.0;
    let a = f32((packed_color >> 24u) & 0xFFu) / 255.0;

    return vec4<f32>(r, g, b, a);
}
