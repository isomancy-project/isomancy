// The scene pipeline: instanced 3D meshes, flat-shaded by one directional light.
//
// Each vertex carries a model-space position + face normal; each instance a full
// model matrix (placement + height via z-scale) and a flat color. The camera
// uniform maps world space to clip space, including a real clip.z so the depth
// buffer resolves occlusion — no CPU painter's sort.

struct Camera {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,   // mesh corner, model space
    @location(1) normal: vec3<f32>,     // face normal, model space
    @location(2) model_0: vec4<f32>,    // per-instance model matrix, column 0
    @location(3) model_1: vec4<f32>,
    @location(4) model_2: vec4<f32>,
    @location(5) model_3: vec4<f32>,
    @location(6) color: vec4<f32>,      // per-instance flat color
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let model = mat4x4<f32>(in.model_0, in.model_1, in.model_2, in.model_3);
    let world = model * vec4<f32>(in.position, 1.0);
    // Upper-left 3×3 transforms the normal. Slabs use axis-aligned normals and no
    // yaw, so the (possibly non-uniform z) scale keeps normalize() correct.
    let m3 = mat3x3<f32>(model[0].xyz, model[1].xyz, model[2].xyz);

    var out: VertexOutput;
    out.clip_position = camera.view_proj * world;
    out.world_normal = normalize(m3 * in.normal);
    out.color = in.color;
    return out;
}

// A fixed world-space directional light plus a small ambient term, so faces
// turned away from the light stay visible.
const AMBIENT: f32 = 0.35;

// Alpha the ghost pass draws the see-through (occluded) player at.
const GHOST_ALPHA: f32 = 0.3;

// Shared lighting: the instance's flat color, lit by one directional light.
fn shade_color(in: VertexOutput) -> vec3<f32> {
    let light = normalize(vec3<f32>(0.4, 0.7, 0.6));
    let n = normalize(in.world_normal);
    let shade = AMBIENT + (1.0 - AMBIENT) * max(dot(n, light), 0.0);
    return in.color.rgb * shade;
}

// Opaque pass: lit color at the instance's own alpha.
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shade_color(in), in.color.a);
}

// Ghost pass: same lit color, but forced to a low fixed alpha so the occluded
// player reads as a translucent silhouette through the geometry in front of it.
@fragment
fn fs_ghost(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shade_color(in), GHOST_ALPHA);
}
