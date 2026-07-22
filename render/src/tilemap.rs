//! The tilemap draw path: a hex grid of tiles read from the ECS `World`.
//!
//! This is the sprite pipeline grown up (M2 → M3). It still owns its GPU
//! resources by value (pipeline, buffers, bind groups), but now draws **many**
//! tiles in one instanced call: a unit quad per vertex, and per-instance
//! `(grid center, tint)`. Tiles come from the `World` — every entity with a
//! [`Sprite`] and an `IHex` position is a tile — projected through `core::math`,
//! then **painter's-sorted on the CPU** (back-to-front) so nearer/higher tiles
//! overdraw farther ones (resolves RN2 for M3; no depth buffer, which keeps
//! alpha blending correct).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2};
use isomancy_core::ecs::World;
use isomancy_core::math::IHex;
use isomancy_subsys::assets::Image;
use wgpu::util::DeviceExt;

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

/// Gather all `(Sprite, IHex)` tiles from `world` into painter's-sorted
/// instances (back-to-front: higher-on-screen rows first, and within a cell a
/// taller tile last so it overdraws the ones behind it).
fn collect_instances(world: &World) -> Vec<Instance> {
    let mut placed: Vec<(f32, f32, Instance)> = Vec::new();
    for (entity, sprite) in world.query::<Sprite>() {
        let Some(hex) = world.get::<IHex>(entity) else {
            continue;
        };
        let base = hex.to_fhex().to_vec2(TILE_SCALE);
        let height = hex.h() as f32;
        let instance = Instance {
            center: [base.x, base.y, height],
            tint: sprite.tint,
        };
        placed.push((base.y, height, instance));
    }
    // Back-to-front: larger grid Y (up/back) drawn first; ties broken so a
    // taller tile (`h`) is drawn later and overdraws its neighbors.
    placed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    placed
        .into_iter()
        .map(|(_, _, instance)| instance)
        .collect()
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
