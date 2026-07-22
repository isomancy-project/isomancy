//! The tilemap draw path: a hex grid of tiles (and actors) read from the `World`.
//!
//! This is the sprite pipeline grown up (M2 → M4). It still owns its GPU
//! resources by value (pipeline, buffers, bind groups), but now draws **many**
//! quads in one instanced call: a unit quad per vertex, and per-instance
//! `(grid center, tint)`. Drawables come from the `World` — every entity with a
//! [`Sprite`] is one, positioned by an **`IHex`** if it is a fixed **tile** or an
//! **`FHex`** if it is a smoothly-moving **actor** (M4). Both project through the
//! same `core::math` path and share one **painter's-sort on the CPU**
//! (back-to-front) so nearer/higher quads overdraw farther ones — a fractional
//! actor lands at the correct depth for free (resolves RN2; no depth buffer,
//! which keeps alpha blending correct).
//!
//! A per-actor [`Visibility`] policy then shapes how an actor reads against tiles
//! in front of it: [`Visibility::Always`] actors fade the raised tiles that would
//! hide them into a translucent **X-ray cutout**, [`Visibility::Occludable`] ones
//! just let painter order hide them, and [`Visibility::Hidden`] ones are skipped.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use isomancy_core::ecs::World;
use isomancy_core::math::{FHex, IHex};
use isomancy_subsys::assets::Image;
use wgpu::util::DeviceExt;

use crate::camera::iso_screen;

/// Half-size of a tile quad, in grid units. Slightly over half a hex step so the
/// diamond/hex tile art tessellates with a little overlap.
const TILE_HALF: f32 = 0.62;

/// Per-axis scale handed to `IHex::to_vec2` — one hex step per grid unit.
const TILE_SCALE: Vec2 = Vec2::new(1.0, 1.0);

/// Quad as two triangles over four corner vertices.
const INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// How many tile instances the instance buffer holds before it must grow.
const INITIAL_INSTANCES: u32 = 256;

/// A drawable tile's appearance, attached to an entity in the `World`.
///
/// For M3 this is just a `tint` multiplied onto the shared tile texture, which
/// is enough to tell tiles apart without a texture registry. A texture/atlas
/// handle will join it when real tile art lands (R3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Linear RGBA color multiplied onto the tile texture.
    pub tint: [f32; 4],
}

impl Sprite {
    /// A tile tinted by `tint` (linear RGBA, each channel `0.0..=1.0`).
    #[must_use]
    pub fn new(tint: [f32; 4]) -> Self {
        Self { tint }
    }
}

/// Per-actor policy governing how an actor is drawn against occluders.
///
/// Attach it to an actor entity (one with an `FHex` position) to override the
/// default. An entity with no `Visibility` component is treated as
/// [`Visibility::Occludable`]. It has no effect on plain tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Always drawn; raised tiles in front of it fade so it shows through (X-ray).
    Always,
    /// Drawn normally; a raised tile in front simply hides it. (Default.)
    Occludable,
    /// Not drawn this frame at all.
    Hidden,
}

/// Alpha multiplier applied to a raised tile that occludes an
/// [`Visibility::Always`] actor, turning the occluder into a translucent X-ray
/// cutout the actor shows through.
const OCCLUSION_ALPHA: f32 = 0.35;

/// One corner of the unit tile quad: grid-space offset from the tile center.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
}

impl Vertex {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];

    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &Self::ATTRS,
    };
}

/// Per-tile instance data: the tile's grid position `(x, y, h)` and its tint.
///
/// Height rides in the `z` slot (not folded into `y`) so the camera's isometric
/// tilt can foreshorten the ground while letting height rise as true "up".
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    center: [f32; 3],
    tint: [f32; 4],
}

impl Instance {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![2 => Float32x3, 3 => Float32x4];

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
    view: [[f32; 4]; 4],
}

/// The unit tile quad, corners in grid units around the tile center. UVs put
/// `(0, 0)` at the top-left, matching the `Image`'s row order (grid Y is up).
const QUAD: [Vertex; 4] = [
    Vertex {
        position: [-TILE_HALF, TILE_HALF],
        uv: [0.0, 0.0],
    },
    Vertex {
        position: [-TILE_HALF, -TILE_HALF],
        uv: [0.0, 1.0],
    },
    Vertex {
        position: [TILE_HALF, -TILE_HALF],
        uv: [1.0, 1.0],
    },
    Vertex {
        position: [TILE_HALF, TILE_HALF],
        uv: [1.0, 0.0],
    },
];

/// The owned GPU resources for drawing the hex tilemap.
pub(crate) struct TilemapPipeline {
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    tile_bind_group: wgpu::BindGroup,
    quad_vertex_buffer: wgpu::Buffer,
    quad_index_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    instance_capacity: u32,
    instance_count: u32,
}

impl TilemapPipeline {
    /// Build the pipeline, camera uniform, and the shared tile texture.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
        tile_texture: &Image,
    ) -> Self {
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (camera_layout, camera_bind_group) = camera_binding(device, &camera_buffer);
        let (tile_layout, tile_bind_group) = upload_tile_texture(device, queue, tile_texture);
        let pipeline = build_pipeline(device, config, &camera_layout, &tile_layout);

        let quad_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tile quad vertices"),
            contents: bytemuck::cast_slice(&QUAD),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let quad_index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tile quad indices"),
            contents: bytemuck::cast_slice(&INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile instances"),
            size: u64::from(INITIAL_INSTANCES) * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            camera_buffer,
            camera_bind_group,
            tile_bind_group,
            quad_vertex_buffer,
            quad_index_buffer,
            instance_buffer,
            instance_capacity: INITIAL_INSTANCES,
            instance_count: 0,
        }
    }

    /// Upload the current camera transform for this frame.
    pub(crate) fn set_camera(&self, queue: &wgpu::Queue, view: Mat4) {
        let uniform = CameraUniform {
            view: view.to_cols_array_2d(),
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    /// Collect every tile in `world`, painter's-sort it, and upload the
    /// instances for this frame (growing the buffer if the map got bigger).
    pub(crate) fn set_tiles(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, world: &World) {
        let instances = collect_instances(world);
        self.instance_count = instances.len() as u32;
        if instances.is_empty() {
            return;
        }
        if self.instance_count > self.instance_capacity {
            self.instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tile instances"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            self.instance_capacity = self.instance_count;
        } else {
            queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&instances));
        }
    }

    /// Record the tilemap draw into an in-progress render pass.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.instance_count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_bind_group(1, &self.tile_bind_group, &[]);
        pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
        pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        pass.set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..INDICES.len() as u32, 0, 0..self.instance_count);
    }
}

/// One drawable placed for a frame: its painter-sort keys, the metadata the
/// X-ray cutout needs, and the GPU instance to emit.
struct Placed {
    /// Grid Y used as the primary (depth) painter-sort key.
    sort_y: f32,
    /// Height, used as the tie-break sort key and to spot raised tiles.
    sort_h: f32,
    /// `true` for an actor (positioned by `FHex`), `false` for a fixed tile.
    is_actor: bool,
    /// `true` when this is an actor with [`Visibility::Always`] — the only kind
    /// that triggers the X-ray cutout.
    xray: bool,
    /// Isometric screen offset of the grid point (no pan/zoom); the cutout
    /// compares these to decide visual overlap.
    screen: Vec2,
    /// The GPU instance emitted for this drawable.
    instance: Instance,
}

/// Gather every drawable in `world`, order it in a two-layer height-aware
/// painter's sort, then apply the X-ray cutout, yielding the instances to upload.
///
/// A [`Sprite`] entity is a **tile** if positioned by an `IHex`, or an **actor**
/// if positioned by an `FHex` (checked first, so an actor's fractional position
/// wins). Drawables split into two layers: **layer 0**, the flat ground
/// (non-actor tiles at `h == 0`), is drawn first; **layer 1**, actors (any
/// height) and raised tiles (`h > 0`), is drawn on top. Within that split the
/// sort is back-to-front — larger grid Y (up/back) first, and within a cell a
/// taller quad last so it overdraws the ones behind it — which also gives a
/// fractional actor correct depth.
///
/// The two layers keep flat ground from ever occluding a standee (a nearer flat
/// tile is layer 0, so it is always drawn *before* the actor and cannot slice
/// it), while raised terrain still can: a raised tile nearer than an actor is
/// layer 1 and, being drawn after it, occludes it — then [`apply_occlusion`]
/// X-ray-ghosts that occluder for [`Visibility::Always`] actors. A raised tile
/// *behind* the actor sorts before it by grid Y, so the actor draws on top.
/// Entities with [`Visibility::Hidden`] are dropped.
fn collect_instances(world: &World) -> Vec<Instance> {
    let mut placed = gather_drawables(world);
    // Two layers, then back-to-front within them: flat ground (layer 0) first so
    // it never slices a standee; actors + raised tiles (layer 1) on top, larger
    // grid Y drawn first, ties broken so a taller quad (`h`) is drawn later.
    placed.sort_by(|a, b| {
        layer(a)
            .cmp(&layer(b))
            .then_with(|| b.sort_y.total_cmp(&a.sort_y))
            .then_with(|| a.sort_h.total_cmp(&b.sort_h))
    });
    // Occlusion needs the final back-to-front order above: within layer 1 a
    // raised tile in front of an `Always` actor still lands after it (both layer
    // 1, sorted by grid Y), so it is faded into the X-ray cutout.
    apply_occlusion(&mut placed);
    placed.into_iter().map(|p| p.instance).collect()
}

/// The painter's-sort layer of a drawable: `0` for flat ground (a non-actor tile
/// at `h == 0`), `1` for everything raised off it (actors and `h > 0` tiles).
fn layer(p: &Placed) -> u8 {
    if p.is_actor || p.sort_h > 0.0 {
        1
    } else {
        0
    }
}

/// Turn every drawable `Sprite` entity in `world` into a [`Placed`], skipping
/// [`Visibility::Hidden`] ones and any `Sprite` with no `IHex`/`FHex` position.
fn gather_drawables(world: &World) -> Vec<Placed> {
    let mut placed = Vec::new();
    for (entity, sprite) in world.query::<Sprite>() {
        let visibility = world
            .get::<Visibility>(entity)
            .copied()
            .unwrap_or(Visibility::Occludable);
        if visibility == Visibility::Hidden {
            continue;
        }
        let Some((hex, is_actor)) = position_of(world, entity) else {
            continue;
        };
        let base = hex.to_vec2(TILE_SCALE);
        let height = hex.h();
        placed.push(Placed {
            sort_y: base.y,
            sort_h: height,
            is_actor,
            xray: is_actor && visibility == Visibility::Always,
            screen: iso_screen(Vec3::new(base.x, base.y, height)),
            instance: Instance {
                center: [base.x, base.y, height],
                tint: sprite.tint,
            },
        });
    }
    placed
}

/// The drawable's grid position and whether it is an actor: an `FHex` (actor,
/// used directly) takes precedence, else an `IHex` (tile, widened to `FHex`),
/// else `None` for a `Sprite` with no position.
fn position_of(world: &World, entity: isomancy_core::ecs::Entity) -> Option<(FHex, bool)> {
    if let Some(fhex) = world.get::<FHex>(entity) {
        return Some((*fhex, true));
    }
    world
        .get::<IHex>(entity)
        .map(|ihex| (ihex.to_fhex(), false))
}

/// Fade the raised tiles that occlude any [`Visibility::Always`] actor into a
/// translucent cutout, so the actor reads through them (X-ray).
///
/// `placed` must already be in back-to-front painter order. For each `Always`
/// actor, a tile is faded when it is raised (`h > 0`), drawn **after** the actor
/// (nearer — a later index), and its iso-screen point sits within ~[`TILE_HALF`]
/// of the actor's in both axes. Each tile fades at most once even when it
/// occludes several actors, so the alpha never stacks below [`OCCLUSION_ALPHA`].
fn apply_occlusion(placed: &mut [Placed]) {
    let mut faded = vec![false; placed.len()];
    for ai in 0..placed.len() {
        if !placed[ai].xray {
            continue;
        }
        let actor_screen = placed[ai].screen;
        for ti in (ai + 1)..placed.len() {
            if faded[ti] || placed[ti].is_actor || placed[ti].sort_h <= 0.0 {
                continue;
            }
            if overlaps(actor_screen, placed[ti].screen) {
                placed[ti].instance.tint[3] *= OCCLUSION_ALPHA;
                faded[ti] = true;
            }
        }
    }
}

/// Whether a tile's iso-screen point lies within ~[`TILE_HALF`] of an actor's in
/// both axes — the test for "this raised tile visually covers the actor".
fn overlaps(actor_screen: Vec2, tile_screen: Vec2) -> bool {
    let d = (tile_screen - actor_screen).abs();
    d.x <= TILE_HALF && d.y <= TILE_HALF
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

/// Upload the shared tile texture and build its bind group (group 1).
fn upload_tile_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &Image,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let (width, height) = image.dimensions();
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tile texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        image.pixels(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(image.bytes_per_row()),
            rows_per_image: Some(height),
        },
        size,
    );

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("tile sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tile bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tile bind group"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    (layout, bind_group)
}

/// Build the tilemap render pipeline: the WGSL shader, the camera + tile bind
/// group layouts, the quad + instance vertex buffers, and an alpha-blended
/// color target matching the surface format.
fn build_pipeline(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    camera_layout: &wgpu::BindGroupLayout,
    tile_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("tilemap shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("tilemap.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tilemap pipeline layout"),
        bind_group_layouts: &[Some(camera_layout), Some(tile_layout)],
        immediate_size: 0,
    });
    // Named locals so the `&[..]` borrows outlive `vertex`/`fragment` (see the
    // sprite→tilemap history: an inline slice would drop too early).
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
        entry_point: Some("fs_main"),
        targets: &targets,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("tilemap pipeline"),
        layout: Some(&layout),
        vertex,
        fragment: Some(fragment),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
