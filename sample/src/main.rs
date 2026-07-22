//! The Isomancy demo game — layer 3, the composition root.
//!
//! For M3 the "game" is a hex tilemap scene. It owns the `winit` event loop and
//! window (architecture rule 5), builds the scene as entities in the `core`
//! `World` (each tile is an entity with an `IHex` position and a
//! [`Sprite`](isomancy::render::Sprite) tint), and each frame hands the `World`
//! plus a [`Camera`](isomancy::render::Camera) to the renderer. Arrow keys pan
//! and `+`/`-` zoom.
//!
//! Everything reaches the engine through the `isomancy` facade; nothing here
//! names `wgpu` — the renderer keeps GPU types behind its own API.

use std::sync::Arc;

use isomancy::core::ecs::World;
use isomancy::core::math::{IHex, Vec2};
use isomancy::render::{Camera, Renderer, Sprite};
use isomancy::subsys::assets::Image;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Radius of the hexagonal map, in tiles from the center.
const MAP_RADIUS: i32 = 6;

/// Grid units the camera pans per arrow-key press.
const PAN_STEP: f32 = 0.6;

fn main() {
    let event_loop = EventLoop::new().expect("create the winit event loop");
    // Redraw on demand (resize / input); no continuous animation yet.
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run the event loop");
}

/// The application state: the scene + view exist up front; the window and
/// renderer are created lazily on `resumed`, when a window can exist.
struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    camera: Camera,
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            world: build_scene(),
            camera: Camera::new(),
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` can fire again (e.g. on Android); build the window once.
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title("Isomancy — hex tilemap");
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                eprintln!("failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };

        let tile = hex_tile_image();
        match Renderer::new(window.clone(), &tile) {
            Ok(renderer) => {
                self.renderer = Some(renderer);
                self.window = Some(window);
            }
            Err(err) => {
                eprintln!("failed to initialize renderer: {err}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.on_key(event) {
                    self.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(renderer) = self.renderer.as_mut() {
                    if let Err(err) = renderer.render(&self.world, &self.camera) {
                        eprintln!("render error: {err}");
                        event_loop.exit();
                    }
                }
            }
            _ => {}
        }
    }
}

impl App {
    /// Apply a key press to the camera; returns `true` if the view changed.
    fn on_key(&mut self, event: KeyEvent) -> bool {
        if event.state != ElementState::Pressed {
            return false;
        }
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        match code {
            KeyCode::ArrowLeft => self.camera.pan(Vec2::new(-PAN_STEP, 0.0)),
            KeyCode::ArrowRight => self.camera.pan(Vec2::new(PAN_STEP, 0.0)),
            KeyCode::ArrowUp => self.camera.pan(Vec2::new(0.0, PAN_STEP)),
            KeyCode::ArrowDown => self.camera.pan(Vec2::new(0.0, -PAN_STEP)),
            KeyCode::Equal | KeyCode::NumpadAdd => self.camera.zoom_by(1.1),
            KeyCode::Minus | KeyCode::NumpadSubtract => self.camera.zoom_by(0.9),
            _ => return false,
        }
        true
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

/// Build the demo scene: a hexagonal patch of tiles as `World` entities, with a
/// raised central cluster so the painter's depth ordering is visibly exercised.
fn build_scene() -> World {
    let mut world = World::new();
    for q in -MAP_RADIUS..=MAP_RADIUS {
        for r in -MAP_RADIUS..=MAP_RADIUS {
            // Hexagonal bound: keep |q|, |r|, |q + r| within the radius.
            if (q + r).abs() > MAP_RADIUS {
                continue;
            }
            let raised = q * q + r * r <= 2;
            let height = if raised { 3 } else { 0 };
            let entity = world.spawn();
            world.insert(entity, IHex::new(q, r, height));
            world.insert(entity, Sprite::new(tile_tint(q, r, raised)));
        }
    }
    world
}

/// A tile's tint: raised tiles are warm gold; the flat field alternates two
/// cool tones so neighboring tiles read apart.
fn tile_tint(q: i32, r: i32, raised: bool) -> [f32; 4] {
    if raised {
        return [0.95, 0.75, 0.35, 1.0];
    }
    if (q - r).rem_euclid(2) == 0 {
        [0.30, 0.55, 0.38, 1.0]
    } else {
        [0.24, 0.44, 0.60, 1.0]
    }
}

/// Generate the shared tile texture: a near-white pointy-top hexagon with a
/// slightly darker rim (so tiles separate) and transparent corners, tinted
/// per-tile by the shader.
fn hex_tile_image() -> Image {
    const SIZE: u32 = 128;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let [r, g, b, a] = hex_pixel(x, y, SIZE);
            pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    Image::from_rgba8(SIZE, SIZE, pixels).expect("128x128 RGBA8 has the right length")
}

/// One pixel of the hex tile: inside a pointy-top hexagon it is white (rim
/// darkened), outside it is transparent.
fn hex_pixel(x: u32, y: u32, size: u32) -> [u8; 4] {
    // √3/2 — the pointy-top hexagon's inradius when its circumradius is 1.
    const S: f32 = 0.866_025_4;
    let half = size as f32 / 2.0;
    let u = ((x as f32 + 0.5 - half) / half).abs();
    let v = ((y as f32 + 0.5 - half) / half).abs();
    // Two half-plane tests (mirrored into the first quadrant) cut the hexagon.
    if u > S || 0.5 * u + S * v > S {
        return [0, 0, 0, 0];
    }
    let edge = (u / S).max((0.5 * u + S * v) / S);
    if edge > 0.9 {
        [180, 180, 195, 255]
    } else {
        [240, 240, 245, 255]
    }
}
