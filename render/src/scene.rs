//! The scene draw path: 3D meshes read from the `World`, drawn with a depth test.
//!
//! This is the M3 tilemap grown into real 3D geometry. Every entity with a
//! [`Shape`] is one drawable — a mesh ([`ShapeKind`]) placed by a model matrix
//! and tinted a flat [`Shape::color`]. Drawables are positioned by an **`FHex`**
//! (a smoothly-moving actor) if present, else an **`IHex`** (a fixed tile); both
//! project through the same `core::math` path. Occlusion is no longer a CPU
//! painter's sort — a real depth buffer resolves it, so instances are uploaded in
//! any order and the GPU keeps the nearest fragment.
//!
//! Drawables are grouped by [`ShapeKind`]: each kind owns a vertex/index buffer
//! and two instance buffers (opaque + ghost), and is drawn with one instanced
//! `draw_indexed` per pass. An optional [`Facing`] yaws each instance's mesh.
//!
//! A [`Visibility::Always`] entity is drawn twice: once in the opaque pass (solid
//! where it is visible) and again in a **ghost pass** (a second pipeline that
//! draws only where the entity is occluded, translucent), so the player reads
//! through walls. [`Visibility::Occludable`]/absent entities draw opaque only;
//! [`Visibility::Hidden`] draw in neither pass.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use isomancy_core::ecs::{Entity, World};
use isomancy_core::math::{FHex, IHex};
use wgpu::util::DeviceExt;

use crate::mesh::{self, Vertex};

/// Per-axis scale handed to `HexVec::to_vec2` — one hex step per grid unit.
const TILE_SCALE: glam::Vec2 = glam::Vec2::new(1.0, 1.0);

/// Thickness of a flat (`h == 0`) hex slab, in grid units — a thin ground tile.
const SLAB_THICKNESS: f32 = 0.25;

/// Extra slab height per unit of hex height `h`: a raised tile grows into a
/// column `SLAB_THICKNESS + h · HEIGHT_PER_LEVEL` tall.
const HEIGHT_PER_LEVEL: f32 = 1.0;

/// How many instances a kind's instance buffer holds before it must grow.
const INITIAL_INSTANCES: u32 = 256;

/// Which procedural mesh an entity draws as.
///
/// Each variant maps to one procedural mesh (see [`crate::mesh`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// A hexagonal prism — the ground/terrain tile.
    HexSlab,
    /// A mockup house — a box body with a gabled roof.
    House,
    /// A capped cylinder.
    Cylinder,
    /// A sphere.
    Sphere,
    /// An upright hexagonal prism — the placeholder actor body.
    Prism,
    /// A flat arrow lying on the ground; a [`Facing`] aims it (the aim marker).
    Marker,
}

/// A drawable's mesh and flat color — the 3D-mesh replacement for the old
/// flat-quad `Sprite`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Which mesh to draw.
    pub kind: ShapeKind,
    /// Linear RGBA flat color, shaded by the scene's directional light.
    pub color: [f32; 4],
}

impl Shape {
    /// A shape drawing `kind`, flat-colored `color` (linear RGBA, `0.0..=1.0`).
    #[must_use]
    pub fn new(kind: ShapeKind, color: [f32; 4]) -> Self {
        Self { kind, color }
    }
}

/// Optional yaw (radians about the vertical axis) applied to a drawable's mesh.
///
/// An entity with no `Facing` faces yaw `0.0`. Tiles leave it off; oriented
/// shapes (a house, a facing actor, the aim marker) set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facing(pub f32);

/// Per-actor policy governing how an actor is drawn against occluders.
///
/// Drives the see-through ghost pass. An entity with no `Visibility` is
/// treated as [`Visibility::Occludable`]; [`Visibility::Hidden`] is skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Always drawn; rendered as a translucent ghost where an occluder covers it.
    Always,
    /// Drawn normally; the depth buffer lets nearer geometry hide it. (Default.)
    Occludable,
    /// Not drawn this frame at all.
    Hidden,
}

/// Per-instance data: a full model matrix (placement + height) and a flat color.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
}

impl Instance {
    const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4
    ];

    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &Self::ATTRS,
    };
}

/// The camera transform as a GPU uniform (a single `mat4x4`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
}

/// A growable per-frame instance buffer plus its current live count.
struct InstanceSet {
    buffer: wgpu::Buffer,
    capacity: u32,
    count: u32,
}

impl InstanceSet {
    /// An empty instance buffer with room for [`INITIAL_INSTANCES`].
    fn new(device: &wgpu::Device) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh instances"),
            size: u64::from(INITIAL_INSTANCES) * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            capacity: INITIAL_INSTANCES,
            count: 0,
        }
    }

    /// Upload this frame's `instances`, growing the buffer if it outgrew capacity.
    fn set(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, instances: &[Instance]) {
        self.count = instances.len() as u32;
        if instances.is_empty() {
            return;
        }
        if self.count > self.capacity {
            self.buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh instances"),
                contents: bytemuck::cast_slice(instances),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            self.capacity = self.count;
        } else {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(instances));
        }
    }
}

/// One kind's GPU meshes: its shared vertex/index buffers plus two per-frame
/// instance sets — `opaque` (every visible instance) and `ghost` (only the
/// [`Visibility::Always`] instances, redrawn see-through where occluded).
struct MeshBuffers {
    kind: ShapeKind,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    opaque: InstanceSet,
    ghost: InstanceSet,
}

impl MeshBuffers {
    /// Upload a kind's mesh and allocate its (empty) instance sets.
    fn new(device: &wgpu::Device, kind: ShapeKind, vertices: &[Vertex], indices: &[u16]) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            kind,
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
            opaque: InstanceSet::new(device),
            ghost: InstanceSet::new(device),
        }
    }

    /// Record an instanced draw of `set` (opaque or ghost) into the render pass.
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, set: &InstanceSet) {
        if set.count == 0 {
            return;
        }
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_vertex_buffer(1, set.buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.index_count, 0, 0..set.count);
    }
}

/// The owned GPU resources for drawing the 3D scene.
///
/// Two pipelines share the mesh/camera resources: `opaque` draws every visible
/// instance depth-tested (`Less`, depth-writing); `ghost` redraws the
/// [`Visibility::Always`] instances where they are occluded (`Greater`, no depth
/// write, alpha-blended) so the player reads through walls.
pub(crate) struct ScenePipeline {
    opaque: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    meshes: Vec<MeshBuffers>,
}

impl ScenePipeline {
    /// Build both pipelines, the camera uniform, and every kind's mesh buffers.
    pub(crate) fn new(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Self {
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (camera_layout, camera_bind_group) = camera_binding(device, &camera_buffer);
        let opaque = build_pipeline(device, config, &camera_layout, PipelineMode::Opaque);
        let ghost = build_pipeline(device, config, &camera_layout, PipelineMode::Ghost);

        Self {
            opaque,
            ghost,
            camera_buffer,
            camera_bind_group,
            meshes: build_meshes(device),
        }
    }

    /// Upload the current camera view-projection for this frame.
    pub(crate) fn set_camera(&self, queue: &wgpu::Queue, view_proj: Mat4) {
        let uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    /// Gather `world`'s drawables and upload each kind's opaque + ghost instances.
    pub(crate) fn set_instances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &World,
    ) {
        let drawables = gather_drawables(world);
        for mesh in &mut self.meshes {
            let opaque: Vec<Instance> = drawables
                .iter()
                .filter(|d| d.kind == mesh.kind)
                .map(|d| d.instance)
                .collect();
            let ghost: Vec<Instance> = drawables
                .iter()
                .filter(|d| d.kind == mesh.kind && d.always)
                .map(|d| d.instance)
                .collect();
            mesh.opaque.set(device, queue, &opaque);
            mesh.ghost.set(device, queue, &ghost);
        }
    }

    /// Draw the opaque scene, then the ghost pass, into an in-progress render pass.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_pipeline(&self.opaque);
        for mesh in &self.meshes {
            mesh.draw(pass, &mesh.opaque);
        }
        pass.set_pipeline(&self.ghost);
        for mesh in &self.meshes {
            mesh.draw(pass, &mesh.ghost);
        }
    }
}

/// A procedural mesh generator: returns a kind's vertices and indices.
type MeshGen = fn() -> (Vec<Vertex>, Vec<u16>);

/// Build the mesh buffers for every [`ShapeKind`] that has a mesh.
fn build_meshes(device: &wgpu::Device) -> Vec<MeshBuffers> {
    let generators: [(ShapeKind, MeshGen); 6] = [
        (ShapeKind::HexSlab, mesh::hex_slab),
        (ShapeKind::House, mesh::house),
        (ShapeKind::Cylinder, mesh::cylinder),
        (ShapeKind::Sphere, mesh::sphere),
        (ShapeKind::Prism, mesh::prism),
        (ShapeKind::Marker, mesh::marker),
    ];
    generators
        .into_iter()
        .map(|(kind, gen)| {
            let (verts, indices) = gen();
            MeshBuffers::new(device, kind, &verts, &indices)
        })
        .collect()
}

/// A gathered drawable: its mesh kind, GPU instance, and whether it ghosts.
struct Drawable {
    kind: ShapeKind,
    instance: Instance,
    /// `true` for a [`Visibility::Always`] entity — drawn opaque *and* as a ghost.
    always: bool,
}

/// Turn every drawable [`Shape`] entity in `world` into a [`Drawable`], skipping
/// [`Visibility::Hidden`] ones, shapes with no `IHex`/`FHex` position, and any
/// kind that has no mesh.
fn gather_drawables(world: &World) -> Vec<Drawable> {
    let mut drawables = Vec::new();
    for (entity, shape) in world.query::<Shape>() {
        let visibility = world
            .get::<Visibility>(entity)
            .copied()
            .unwrap_or(Visibility::Occludable);
        if visibility == Visibility::Hidden || !has_mesh(shape.kind) {
            continue;
        }
        let Some(hex) = position_of(world, entity) else {
            continue;
        };
        let facing = world.get::<Facing>(entity).map_or(0.0, |f| f.0);
        let model = model_matrix(shape.kind, hex, facing);
        drawables.push(Drawable {
            kind: shape.kind,
            always: visibility == Visibility::Always,
            instance: Instance {
                model: model.to_cols_array_2d(),
                color: shape.color,
            },
        });
    }
    drawables
}

/// Whether a mesh exists for `kind`. Every current [`ShapeKind`] has one; a
/// future variant added without a mesh falls through here and is skipped.
fn has_mesh(kind: ShapeKind) -> bool {
    matches!(
        kind,
        ShapeKind::HexSlab
            | ShapeKind::House
            | ShapeKind::Cylinder
            | ShapeKind::Sphere
            | ShapeKind::Prism
            | ShapeKind::Marker
    )
}

/// The entity's grid position: an `FHex` (actor) takes precedence, else an
/// `IHex` (tile, widened to `FHex`), else `None` for a `Shape` with no position.
fn position_of(world: &World, entity: Entity) -> Option<FHex> {
    if let Some(fhex) = world.get::<FHex>(entity) {
        return Some(*fhex);
    }
    world.get::<IHex>(entity).map(|ihex| ihex.to_fhex())
}

/// Build a drawable's model matrix: `translate(x, y, base_z) · rotate_z(facing) ·
/// scale(1, 1, z_scale)`, placing the mesh's base on its tile and yawing it by
/// `facing` (which applies to every kind, so the marker and actor orient).
///
/// The hex slab rises from `z = 0` and uses a non-uniform `z`-scale to encode
/// terrain height; every other kind keeps its authored mesh size (uniform scale,
/// so normals are never sheared) and is lifted so its base rests on the terrain
/// **surface** — the slab top at that cell (see [`surface_height`]).
fn model_matrix(kind: ShapeKind, hex: FHex, facing: f32) -> Mat4 {
    let base = hex.to_vec2(TILE_SCALE);
    let h = hex.h();
    let (base_z, z_scale) = match kind {
        ShapeKind::HexSlab => (0.0, surface_height(h)),
        _ => (surface_height(h), 1.0),
    };
    let scale = Vec3::new(1.0, 1.0, z_scale);
    let rotation = Quat::from_rotation_z(facing);
    let translation = Vec3::new(base.x, base.y, base_z);
    Mat4::from_scale_rotation_translation(scale, rotation, translation)
}

/// The terrain surface height (slab top) at hex height `h`: [`SLAB_THICKNESS`]
/// when flat (`h == 0`), growing by [`HEIGHT_PER_LEVEL`] per height unit. It is
/// both the hex slab's `z`-scale and the `z` a non-slab shape's base rests at.
fn surface_height(h: f32) -> f32 {
    SLAB_THICKNESS + h * HEIGHT_PER_LEVEL
}

/// The camera uniform's bind group (group 0), visible to the vertex stage.
fn camera_binding(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera bind group layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera bind group"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (layout, bind_group)
}

/// Which of the two scene pipelines to build (see [`ScenePipeline`]).
#[derive(Clone, Copy)]
enum PipelineMode {
    /// The normal solid pass: `Less` depth test, depth-writing, `fs_main`.
    Opaque,
    /// The see-through pass: `Greater` depth test (draw only where occluded), no
    /// depth write, alpha-blended, `fs_ghost` (a fixed low alpha).
    Ghost,
}

impl PipelineMode {
    /// The fragment entry point this mode draws with.
    fn fragment_entry(self) -> &'static str {
        match self {
            PipelineMode::Opaque => "fs_main",
            PipelineMode::Ghost => "fs_ghost",
        }
    }

    /// The depth-stencil state: `Opaque` writes depth and keeps nearer fragments;
    /// `Ghost` keeps farther (occluded) fragments and leaves the depth buffer.
    fn depth_stencil(self) -> wgpu::DepthStencilState {
        let (write, compare) = match self {
            PipelineMode::Opaque => (true, wgpu::CompareFunction::Less),
            PipelineMode::Ghost => (false, wgpu::CompareFunction::Greater),
        };
        wgpu::DepthStencilState {
            format: crate::renderer::DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }
    }
}

/// Build one scene render pipeline (opaque or ghost per `mode`): the WGSL
/// shader, the camera bind group layout, the mesh + instance vertex buffers, an
/// alpha-blended color target matching the surface, and the mode's depth test.
fn build_pipeline(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    camera_layout: &wgpu::BindGroupLayout,
    mode: PipelineMode,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene pipeline layout"),
        bind_group_layouts: &[Some(camera_layout)],
        immediate_size: 0,
    });
    // Named locals so the `&[..]` borrows outlive `vertex`/`fragment`.
    let buffers = [Some(Vertex::LAYOUT), Some(Instance::LAYOUT)];
    let targets = [Some(wgpu::ColorTargetState {
        format: config.format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];

    let vertex = wgpu::VertexState {
        module: &shader,
        entry_point: Some("vs_main"),
        buffers: &buffers,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    };
    let fragment = wgpu::FragmentState {
        module: &shader,
        entry_point: Some(mode.fragment_entry()),
        targets: &targets,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene pipeline"),
        layout: Some(&layout),
        vertex,
        fragment: Some(fragment),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(mode.depth_stencil()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
