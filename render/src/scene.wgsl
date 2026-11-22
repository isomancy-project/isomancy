// The scene pipeline: instanced 3D meshes, flat-shaded by one directional light.
//
// Each vertex carries a model-space position + face normal; each instance a full
// model matrix (placement + height via z-scale) and a flat color. The camera
// uniform maps world space to clip space, including a real clip.z so the depth
// buffer resolves occlusion - no CPU painter's sort.
//
// World space has a skewed hex basis, where `dot` and `normalize` do not measure
// true angles and lengths. Normals are therefore converted to the orthonormal
// reference frame before lighting.

struct Camera {
    view_proj: mat4x4<f32>,          // World space to clip space.
    world_to_reference: mat4x4<f32>, // World space to the orthonormal reference frame.
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,       // The mesh corner, world space (model).
    @location(1) direction: vec3<f32>,      // The directional normal, world space (model).
    @location(2) model_matrix_0: vec4<f32>, // The model matrix.
    @location(3) model_matrix_1: vec4<f32>,
    @location(4) model_matrix_2: vec4<f32>,
    @location(5) model_matrix_3: vec4<f32>,
    @location(6) color: vec4<f32>,          // Per-instance flat color
};

struct VertexOutput {
    // Invariant, so that the ghost stages compute exactly the same depth.
    @invariant @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>, // In the reference frame.
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let model = mat4x4<f32>(
        in.model_matrix_0,
        in.model_matrix_1,
        in.model_matrix_2,
        in.model_matrix_3
    );
    let world = model * vec4<f32>(in.position, 1.0);

    var out: VertexOutput;
    out.clip_position = camera.view_proj * world;
    // The model matrix may only rotate and scale z. A z-scale is safe only for
    // meshes whose normals are all vertical or horizontal, such as the hex slab.
    let direction = model * vec4<f32>(in.direction, 0.0);
    out.normal = normalize((camera.world_to_reference * direction).xyz);
    out.color = in.color;
    return out;
}

// The ambient share of the light, so faces turned away from the fixed directional
// light stay visible.
const AMBIENT: f32 = 0.35;

// The opacity of the hidden parts of always-visible actors.
const GHOST_ALPHA: f32 = 0.3;

// Shared lighting: the instance's flat color, lit by one directional light.
fn shade_color(in: VertexOutput) -> vec3<f32> {
    // The direction toward the light, in the reference frame.
    let light = normalize(vec3<f32>(0.4, 0.7, 0.6));
    let n = normalize(in.normal);
    let shade = AMBIENT + (1.0 - AMBIENT) * max(dot(n, light), 0.0);
    return in.color.rgb * shade;
}

// Solid stages: lit color at the instance's own alpha.
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shade_color(in), in.color.a);
}

// Ghost stages: same lit color, but forced to a low fixed alpha so a hidden actor
// reads as a translucent silhouette through the geometry in front of it.
@fragment
fn fs_ghost(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shade_color(in), GHOST_ALPHA);
}
