//! The scene draw path: 3D meshes read from the `World`, drawn with a depth test.
//!
//! This is the M3 tilemap grown into real 3D geometry. Every entity with a
//! [`Shape`] is one drawable - a mesh ([`ShapeKind`]) placed by a model matrix
//! and tinted a flat [`Shape::color`]. Drawables are positioned by an **`FHex`**
//! (a smoothly-moving actor) if present, else an **`IHex`** (a fixed tile); both
//! project through the same `core::math` path. Occlusion is no longer a CPU
//! painter's sort - a real depth buffer resolves it, so instances are uploaded in
//! any order and the GPU keeps the nearest fragment.
//!
//! Drawables are grouped by [`ShapeKind`]: each kind owns a vertex/index buffer
//! and two instance buffers (`world` + `always`), and is drawn with one instanced
//! `draw_indexed` per [`Stage`]. An optional [`Facing`] yaws each instance's mesh.
//!
//! # Always-visible actors
//!
//! [`Visibility::Always`] actors show through the world as translucent ghosts,
//! but hide each other: at every pixel, only the nearest one is drawn. The
//! stages of a frame are:
//!
//! 1. [`Stage::World`] draws everything else.
//! 2. [`Stage::Actors`] draws the actors where they are visible, and marks those
//!    pixels in the stencil buffer. The nearest actor there must be visible, so
//!    these pixels need no ghost.
//! 3. At every other pixel, all the actors are behind the world, so the world's
//!    depth no longer matters. The depth buffer is cleared, and
//!    [`Stage::GhostDepth`] finds the nearest actor surface.
//! 4. [`Stage::GhostColor`] blends only that surface over the world.

use bytemuck::{Pod, Zeroable};
use isomancy_core::ecs::World;
use isomancy_core::math::{Dot, Matrix, Rotation3D};
use wgpu::util::DeviceExt;

use crate::mesh::{self, Vertex};
use crate::{Camera, WorldPoint, WorldSpace, WorldToWorld, WorldVector};

/// Thickness of a flat (`h == 0`) hex slab, in grid units - a thin ground tile.
const SLAB_THICKNESS: f32 = 0.25;

/// Extra slab height per unit of hex height `h`: a raised tile grows into a
/// column `SLAB_THICKNESS + h · HEIGHT_PER_LEVEL` tall.
const HEIGHT_PER_LEVEL: f32 = 1.0;

/// The stencil value of pixels that show an always-visible actor, so they get no
/// ghost.
const ACTOR_VISIBLE: u32 = 1;

/// How many instances a kind's instance buffer holds before it must grow.
const INITIAL_INSTANCES: u32 = 256;

/// Which procedural mesh an entity draws as.
///
/// Each variant maps to one procedural mesh (see [`crate::mesh`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// A hexagonal prism - the ground/terrain tile.
    HexSlab,
    /// A mockup house - a box body with a gabled roof.
    House,
    /// A capped cylinder.
    Cylinder,
    /// A sphere.
    Sphere,
    /// An upright hexagonal prism - the placeholder actor body.
    Prism,
    /// A flat arrow lying on the ground; a [`Facing`] aims it (the aim marker).
    Marker,
}

/// A drawable's mesh and flat color - the 3D-mesh replacement for the old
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
    /// Never hidden by the world: drawn as a translucent ghost where something
    /// covers it. Only a nearer `Always` entity hides it.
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
    model: Matrix<4, 4>,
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
/// instance sets - `always` (the [`Visibility::Always`] instances) and `world`
/// (all others that are drawn).
struct MeshBuffers {
    kind: ShapeKind,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    world: InstanceSet,
    always: InstanceSet,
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
            world: InstanceSet::new(device),
            always: InstanceSet::new(device),
        }
    }

    /// Record an instanced draw of `set` (`world` or `always`) into the render pass.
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

/// What one frame is drawn into.
pub(crate) struct FrameTarget<'a> {
    /// The color image, cleared to `background` first.
    pub color: &'a wgpu::TextureView,
    /// A texture in [`DEPTH_FORMAT`](crate::renderer::DEPTH_FORMAT).
    pub depth: &'a wgpu::TextureView,
    pub background: wgpu::Color,
}

/// The owned GPU resources for drawing the 3D scene: the meshes, and one pipeline
/// per [`Stage`].
pub(crate) struct ScenePipeline {
    world: wgpu::RenderPipeline,
    actors: wgpu::RenderPipeline,
    ghost_depth: wgpu::RenderPipeline,
    ghost_color: wgpu::RenderPipeline,
    meshes: Vec<MeshBuffers>,
}

impl ScenePipeline {
    /// Build every stage's pipeline and every kind's mesh buffers.
    pub(crate) fn new(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        camera: &Camera,
    ) -> Self {
        let build = |stage| build_pipeline(device, config, camera.get_bind_layout(), stage);
        Self {
            world: build(Stage::World),
            actors: build(Stage::Actors),
            ghost_depth: build(Stage::GhostDepth),
            ghost_color: build(Stage::GhostColor),
            meshes: build_meshes(device),
        }
    }

    /// Gather `world`'s drawables and upload each kind's instances.
    pub(crate) fn set_instances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &World,
    ) {
        let drawables = gather_drawables(world);
        for mesh in &mut self.meshes {
            let (always, world): (Vec<&Drawable>, Vec<&Drawable>) = drawables
                .iter()
                .filter(|d| d.kind == mesh.kind)
                .partition(|d| d.always);
            let instances = |set: Vec<&Drawable>| -> Vec<Instance> {
                set.into_iter().map(|d| d.instance).collect()
            };
            mesh.world.set(device, queue, &instances(world));
            mesh.always.set(device, queue, &instances(always));
        }
    }

    /// Clear `target` and draw all [stages](self#always-visible-actors) into it.
    pub(crate) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &FrameTarget<'_>,
        camera: &Camera,
    ) {
        self.draw_solid(encoder, target, camera);
        self.draw_ghosts(encoder, target, camera);
    }

    /// Draw everything that is visible, leaving [`ACTOR_VISIBLE`] in the stencil
    /// buffer where that is an always-visible actor, and 0 elsewhere.
    fn draw_solid(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &FrameTarget<'_>,
        camera: &Camera,
    ) {
        let color_load = wgpu::LoadOp::Clear(target.background);
        let stencil_ops = wgpu::Operations {
            load: wgpu::LoadOp::Clear(0),
            store: wgpu::StoreOp::Store,
        };
        let mut pass = begin_pass(encoder, "solid pass", target, color_load, stencil_ops);
        pass.set_bind_group(0, camera.get_bind_group(), &[]);

        pass.set_pipeline(&self.world);
        for mesh in &self.meshes {
            mesh.draw(&mut pass, &mesh.world);
        }
        pass.set_stencil_reference(ACTOR_VISIBLE);
        pass.set_pipeline(&self.actors);
        self.draw_always(&mut pass);
    }

    /// Blend the ghosts over the pixels where no always-visible actor is visible.
    ///
    /// This needs its own pass, because the depth buffer must be cleared first.
    fn draw_ghosts(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &FrameTarget<'_>,
        camera: &Camera,
    ) {
        let stencil_ops = wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Discard,
        };
        let color_load = wgpu::LoadOp::Load;
        let mut pass = begin_pass(encoder, "ghost pass", target, color_load, stencil_ops);
        pass.set_bind_group(0, camera.get_bind_group(), &[]);

        pass.set_stencil_reference(0);
        for pipeline in [&self.ghost_depth, &self.ghost_color] {
            pass.set_pipeline(pipeline);
            self.draw_always(&mut pass);
        }
    }

    /// Draw every always-visible actor with the current pipeline.
    fn draw_always(&self, pass: &mut wgpu::RenderPass<'_>) {
        for mesh in &self.meshes {
            mesh.draw(pass, &mesh.always);
        }
    }
}

/// Begin a render pass into `target` with a freshly cleared depth buffer, which
/// is discarded at the end of the pass.
fn begin_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    target: &FrameTarget<'_>,
    color_load: wgpu::LoadOp<wgpu::Color>,
    stencil_ops: wgpu::Operations<u32>,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target.color,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: color_load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: target.depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: Some(stencil_ops),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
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

/// A gathered drawable: its mesh kind, GPU instance, and which set it is in.
struct Drawable {
    kind: ShapeKind,
    instance: Instance,
    /// `true` for a [`Visibility::Always`] entity.
    always: bool,
}

/// Turn every drawable [`Shape`] entity in `world` into a [`Drawable`],
/// skipping [`Visibility::Hidden`] ones, shapes with no position, and any kind
/// that has no mesh.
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
        let Some(hex) = world.get::<WorldPoint>(entity) else {
            continue;
        };
        let facing = world.get::<Facing>(entity).map_or(0.0, |f| f.0);
        let model = create_model(shape.kind, hex, facing);
        drawables.push(Drawable {
            kind: shape.kind,
            always: visibility == Visibility::Always,
            instance: Instance {
                model,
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

/// Build a drawable's model matrix: `translate(x, y, base_z) · rotate_z(facing) ·
/// scale(1, 1, z_scale)`, placing the mesh's base on its tile and yawing it by
/// `facing` (which applies to every kind, so the marker and actor orient).
///
/// The hex slab rises from `z = 0` and uses a non-uniform `z`-scale to encode
/// terrain height; every other kind keeps its authored mesh size (uniform scale,
/// so normals are never sheared) and is lifted so its base rests on the terrain
/// **surface** - the slab top at that cell (see [`surface_height`]).
fn create_model(kind: ShapeKind, hex: &WorldPoint, facing: f32) -> Matrix<4, 4> {
    let h = hex.z();
    let (base_z, z_scale) = match kind {
        ShapeKind::HexSlab => (0.0, surface_height(h)),
        _ => (surface_height(h), 1.0),
    };
    let rotation = Rotation3D::<WorldSpace>::from_radians([0.0, 0.0, 1.0], facing);
    let translation = WorldVector::new(hex.x(), hex.y(), base_z);
    let t = WorldToWorld::new(Matrix::new([
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, z_scale],
    ]));
    rotation.to_transform().dot(&t).to_affine(&translation)
}

/// The terrain surface height (slab top) at hex height `h`: a thin slab when flat
/// (`h == 0`), growing linearly with `h`. It is both the hex slab's `z`-scale and
/// the `z` a non-slab shape's base rests at.
#[must_use]
pub fn surface_height(h: f32) -> f32 {
    SLAB_THICKNESS + h * HEIGHT_PER_LEVEL
}

/// A step in drawing a frame, each with its own pipeline. They run in this order;
/// see [Always-visible actors](self#always-visible-actors).
#[derive(Clone, Copy)]
enum Stage {
    /// Draw everything but the always-visible actors.
    World,
    /// Draw the visible parts of those actors and mark them in the stencil buffer.
    Actors,
    /// At the unmarked pixels, find the depth of the nearest actor.
    GhostDepth,
    /// Blend the surface at that depth over the world.
    GhostColor,
}

impl Stage {
    /// The fragment entry point this stage draws with.
    fn fragment_entry(self) -> &'static str {
        match self {
            Stage::World | Stage::Actors => "fs_main",
            Stage::GhostDepth | Stage::GhostColor => "fs_ghost",
        }
    }

    /// The color channels this stage writes.
    fn color_writes(self) -> wgpu::ColorWrites {
        match self {
            Stage::GhostDepth => wgpu::ColorWrites::empty(),
            Stage::World | Stage::Actors | Stage::GhostColor => wgpu::ColorWrites::ALL,
        }
    }

    /// The depth and stencil tests. `GhostColor` keeps only the surface that
    /// `GhostDepth` found; every other stage keeps the nearest surface so far.
    fn depth_stencil(self) -> wgpu::DepthStencilState {
        let (write, compare) = match self {
            Stage::World | Stage::Actors | Stage::GhostDepth => (true, wgpu::CompareFunction::Less),
            Stage::GhostColor => (false, wgpu::CompareFunction::Equal),
        };
        wgpu::DepthStencilState {
            format: crate::renderer::DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: self.stencil(),
            bias: wgpu::DepthBiasState::default(),
        }
    }

    /// The stencil test, against the reference value set by the render pass.
    fn stencil(self) -> wgpu::StencilState {
        use wgpu::{CompareFunction, StencilOperation};
        let (compare, pass_op) = match self {
            Stage::World => return wgpu::StencilState::default(),
            Stage::Actors => (CompareFunction::Always, StencilOperation::Replace),
            Stage::GhostDepth => (CompareFunction::Equal, StencilOperation::Keep),
            // Incrementing makes the test fail from then on, so surfaces at the
            // same depth are not blended on top of each other.
            Stage::GhostColor => (CompareFunction::Equal, StencilOperation::IncrementClamp),
        };
        let face = wgpu::StencilFaceState {
            compare,
            fail_op: StencilOperation::Keep,
            depth_fail_op: StencilOperation::Keep,
            pass_op,
        };
        wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0xff,
        }
    }
}

/// Build the render pipeline for `stage`: the WGSL shader, the camera bind group
/// layout, the mesh + instance vertex buffers, an alpha-blended color target
/// matching the surface, and the stage's depth and stencil tests.
fn build_pipeline(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    camera_layout: &wgpu::BindGroupLayout,
    stage: Stage,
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
        write_mask: stage.color_writes(),
    })];

    let vertex = wgpu::VertexState {
        module: &shader,
        entry_point: Some("vs_main"),
        buffers: &buffers,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    };
    let fragment = wgpu::FragmentState {
        module: &shader,
        entry_point: Some(stage.fragment_entry()),
        targets: &targets,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene pipeline"),
        layout: Some(&layout),
        vertex,
        fragment: Some(fragment),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(stage.depth_stencil()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests;
