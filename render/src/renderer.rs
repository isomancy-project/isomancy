//! The [`Renderer`] — the `wgpu` stack and the per-frame loop.
//!
//! M1 stands up the `wgpu` stack (instance → surface → adapter → device/queue →
//! swapchain) and clears the frame; later it reads the ECS `World` and draws its
//! entities through the [`ScenePipeline`](crate::scene::ScenePipeline) as
//! flat-shaded 3D meshes, resolved by a depth buffer, viewed by a [`Camera`].
//! The public API is synchronous — `wgpu`'s async init is driven to completion
//! with `pollster` — so `sample` needs no async runtime. Each draw path lives in
//! its own module; the `Renderer` owns the shared GPU core
//! (surface/device/queue/config + depth buffer) and composes those pipelines.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use isomancy_core::ecs::World;
use winit::window::Window;

use crate::camera::Camera;
use crate::scene::ScenePipeline;

/// The depth buffer format, shared by the depth texture and the pipeline's
/// depth-stencil state so they always match.
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The background the frame is cleared to before the scene is drawn.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.02,
    b: 0.05,
    a: 1.0,
};

/// Draws engine state to a window with `wgpu`.
///
/// Owns the GPU core — surface, device, queue, swapchain config, depth buffer —
/// and composes the per-object draw paths (today the [`ScenePipeline`]). Built
/// from a window handle; driven per-frame by `sample` (see [`Renderer::render`]).
pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    scene: ScenePipeline,
}

impl Renderer {
    /// Initialize the GPU for `window` and prepare to draw the scene.
    ///
    /// Blocks on `wgpu`'s asynchronous adapter/device requests. The `Arc<Window>`
    /// is handed to the surface, which keeps the window alive for its own life.
    ///
    /// # Errors
    /// A [`RendererError`] if any `wgpu` init step fails (no surface, no adapter,
    /// no device, or no default surface configuration for this adapter).
    pub fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let Gpu {
            surface,
            device,
            queue,
            config,
        } = pollster::block_on(Gpu::init(window, width, height))?;

        let depth_view = create_depth_view(&device, &config);
        let scene = ScenePipeline::new(&device, &config);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            scene,
        })
    }

    /// Reconfigure the surface to a new size, recreating the depth buffer to match.
    ///
    /// A zero dimension (a minimized window) is ignored — configuring a
    /// zero-sized surface is invalid. The camera reads the size at draw time, so
    /// nothing else needs recomputing here.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, &self.config);
    }

    /// Draw one frame: project `world`'s meshes through `camera`, clear color and
    /// depth, draw the depth-tested scene, and present.
    ///
    /// Transient surface errors are handled here so `sample` never has to know
    /// `wgpu` — `Lost`/`Outdated` reconfigure and skip the frame, `Timeout` is
    /// skipped. Only an unrecoverable error surfaces to the caller.
    ///
    /// # Errors
    /// [`RendererError::Surface`] on an unrecoverable surface error (a validation
    /// failure); the caller should treat it as fatal.
    pub fn render(&mut self, world: &World, camera: &Camera) -> Result<(), RendererError> {
        let view_proj = camera.view_proj((self.config.width, self.config.height));
        self.scene.set_camera(&self.queue, view_proj);
        self.scene.set_instances(&self.device, &self.queue, world);

        use wgpu::CurrentSurfaceTexture as Frame;
        let frame = match self.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => frame,
            Frame::Outdated | Frame::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Frame::Timeout | Frame::Occluded => return Ok(()),
            Frame::Validation => return Err(RendererError::Surface),
        };
        let view_tex = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame encoder"),
            });

        let ops = wgpu::Operations {
            load: wgpu::LoadOp::Clear(CLEAR_COLOR),
            store: wgpu::StoreOp::Store,
        };
        let color_attachment = wgpu::RenderPassColorAttachment {
            view: &view_tex,
            resolve_target: None,
            depth_slice: None,
            ops,
        };
        let depth_attachment = wgpu::RenderPassDepthStencilAttachment {
            view: &self.depth_view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene pass"),
                color_attachments: &[Some(color_attachment)],
                depth_stencil_attachment: Some(depth_attachment),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.scene.draw(&mut pass);
        }

        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(())
    }
}

/// Create the depth buffer's texture view, sized to the surface `config`.
///
/// Called at init and again on every [`Renderer::resize`] so the depth
/// attachment always matches the color attachment's dimensions.
fn create_depth_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth texture"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The results of `wgpu` init, grouped so [`Renderer::new`] can destructure them.
struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
}

impl Gpu {
    /// Instance → surface → adapter → device/queue → configured swapchain.
    async fn init(window: Arc<Window>, width: u32, height: u32) -> Result<Self, RendererError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        let surface = instance
            .create_surface(window)
            .map_err(RendererError::CreateSurface)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(RendererError::RequestAdapter)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("isomancy device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::default(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(RendererError::RequestDevice)?;
        let config = surface
            .get_default_config(&adapter, width, height)
            .ok_or(RendererError::NoSurfaceConfig)?;
        surface.configure(&device, &config);
        Ok(Self {
            surface,
            device,
            queue,
            config,
        })
    }
}

/// A `wgpu` initialization failure — one variant per fallible setup step.
#[derive(Debug)]
#[non_exhaustive]
pub enum RendererError {
    /// A drawing surface could not be created for the window.
    CreateSurface(wgpu::CreateSurfaceError),
    /// No GPU adapter matched the request.
    RequestAdapter(wgpu::RequestAdapterError),
    /// A logical device / queue could not be opened on the adapter.
    RequestDevice(wgpu::RequestDeviceError),
    /// The adapter offered no default configuration for this surface.
    NoSurfaceConfig,
    /// An unrecoverable error while acquiring a frame to draw into.
    Surface,
}

impl fmt::Display for RendererError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RendererError::CreateSurface(_) => f.write_str("failed to create a wgpu surface"),
            RendererError::RequestAdapter(_) => f.write_str("no suitable GPU adapter found"),
            RendererError::RequestDevice(_) => f.write_str("failed to open a GPU device"),
            RendererError::NoSurfaceConfig => {
                f.write_str("adapter has no default configuration for this surface")
            }
            RendererError::Surface => f.write_str("unrecoverable surface error while drawing"),
        }
    }
}

impl Error for RendererError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            RendererError::CreateSurface(source) => Some(source),
            RendererError::RequestAdapter(source) => Some(source),
            RendererError::RequestDevice(source) => Some(source),
            RendererError::NoSurfaceConfig => None,
            RendererError::Surface => None,
        }
    }
}
