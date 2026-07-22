// The tilemap pipeline: draw many tiles as instanced, tinted, textured quads.
//
// One unit quad (per-vertex position + uv) is drawn once per tile. Each tile's
// grid-space center and tint arrive as per-instance attributes; the shared
// camera uniform maps grid space to clip space. Painter's ordering is done on
// the CPU (instances are uploaded back-to-front), so there is no depth test.

struct Camera {
    view: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

@group(1) @binding(0) var tile_texture: texture_2d<f32>;
@group(1) @binding(1) var tile_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,  // quad corner, grid units around the center
    @location(1) uv: vec2<f32>,
    @location(2) center: vec3<f32>,    // per-instance: tile position (x, y, height)
    @location(3) tint: vec4<f32>,      // per-instance: color multiplier
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    // The quad corner offsets the tile on the ground plane (x, y); height (z)
    // is carried through so the camera can raise it isometrically.
    let world = vec3<f32>(in.center.xy + in.position, in.center.z);
    out.clip_position = camera.view * vec4<f32>(world, 1.0);
    out.uv = in.uv;
    out.tint = in.tint;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(tile_texture, tile_sampler, in.uv) * in.tint;
}
