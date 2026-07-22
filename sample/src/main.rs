//! The Isomancy demo game — layer 3, the composition root.
//!
//! For M4 the scene gains life: a player character glides across the hex field,
//! the camera follows it, and a stationary NPC demonstrates the occlusion
//! policy. It owns the `winit` event loop and window (architecture rule 5),
//! builds the scene as entities in the `core` `World` (tiles carry an `IHex`
//! position and a [`Sprite`](isomancy::render::Sprite) tint; actors carry an
//! `FHex` position instead), and each frame steps the game then hands the
//! `World` plus a [`Camera`](isomancy::render::Camera) to the renderer.
//!
//! Controls: **WASD** or the **arrow keys** move the player (speed scaled by the
//! frame delta, so diagonals aren't faster); `+`/`-` zoom. The player has
//! [`Visibility::Always`], so raised tiles that would cover it fade to a
//! translucent X-ray; the NPC is left [`Occludable`](isomancy::render::Visibility::Occludable),
//! so the raised central cluster simply hides it — the contrast is the point.
//!
//! Everything reaches the engine through the `isomancy` facade; nothing here
//! names `wgpu` — the renderer keeps GPU types behind its own API.

use std::sync::Arc;

use isomancy::core::ecs::{Entity, World};
use isomancy::core::math::{FHex, IHex, Vec2};
use isomancy::core::time::Clock;
use isomancy::render::{Camera, Renderer, RendererError, Sprite, Visibility};
use isomancy::subsys::assets::Image;
use isomancy::subsys::input::{InputState, Key};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Radius of the hexagonal map, in tiles from the center.
const MAP_RADIUS: i32 = 6;

/// How fast the player moves, in grid units per second.
const SPEED: f32 = 4.0;

/// Height lift applied to an actor's `FHex` so its sprite draws above the flat
/// tile it stands on (in the same height units as the tiles' integer `h`).
const ACTOR_LIFT: f32 = 0.4;

/// Per-frame zoom multiplier while `+` / `-` is held (its reciprocal zooms out).
/// A gentle factor makes held-key zoom feel smooth rather than jumpy.
const ZOOM_STEP: f32 = 1.001;

/// The player's starting grid-space position (the map origin).
const PLAYER_START: Vec2 = Vec2::ZERO;

/// The NPC's grid-space position — a few tiles up/back (larger grid Y) so the
/// raised central cluster sits between it and the viewer and hides it.
const NPC_POS: Vec2 = Vec2::new(0.0, 3.0);

/// The player's tint: a bright magenta that reads against the cool/gold tiles.
const PLAYER_TINT: [f32; 4] = [1.0, 0.15, 0.85, 1.0];

/// The NPC's tint: a warm orange, distinct from both the player and the tiles.
const NPC_TINT: [f32; 4] = [0.9, 0.35, 0.1, 1.0];

fn main() {
    let event_loop = EventLoop::new().expect("create the winit event loop");
    // Poll continuously so movement animates every iteration (`about_to_wait`
    // then requests the next redraw).
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run the event loop");
}

/// Marker component tagging the player entity (kept for game-side queries).
struct Player;

/// The application state: the scene, view, input, and clock exist up front; the
/// window and renderer are created lazily on `resumed`, when a window can exist.
struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    camera: Camera,
    input: InputState,
    clock: Clock,
    /// The player entity, so its `FHex` can be rewritten each frame.
    player: Entity,
    /// The player's continuous grid-space position (the source of truth; the
    /// entity's `FHex` is derived from it each frame).
    player_pos: Vec2,
}

impl App {
    fn new() -> Self {
        let mut world = build_scene();
        spawn_npc(&mut world);
        let player = spawn_player(&mut world, PLAYER_START);
        Self {
            window: None,
            renderer: None,
            world,
            camera: Camera::new(),
            input: InputState::new(),
            clock: Clock::new(),
            player,
            player_pos: PLAYER_START,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` can fire again (e.g. on Android); build the window once.
        if self.window.is_some() {
            return;
        }
        let attributes =
            Window::default_attributes().with_title("Isomancy — move with WASD / arrows");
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
            }
            WindowEvent::KeyboardInput { event, .. } => self.input.process_key(&event),
            WindowEvent::RedrawRequested => {
                let dt = self.clock.tick().as_secs_f32();
                self.step(dt);
                if let Err(err) = self.draw() {
                    eprintln!("render error: {err}");
                    event_loop.exit();
                }
                self.input.end_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Under `ControlFlow::Poll`, drive a fresh frame every iteration.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl App {
    /// Render the current frame, if the renderer exists yet.
    fn draw(&mut self) -> Result<(), RendererError> {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.render(&self.world, &self.camera)?;
        }
        Ok(())
    }

    /// Advance the game by `dt` seconds: move the player, apply zoom, sync the
    /// player entity's position, and re-center the camera on it.
    fn step(&mut self, dt: f32) {
        self.apply_movement(dt);
        self.apply_zoom();
        if let Some(fhex) = self.world.get_mut::<FHex>(self.player) {
            *fhex = actor_fhex(self.player_pos);
        }
        self.camera.look_at(self.player_pos);
    }

    /// Integrate the held movement keys into the player's grid position.
    fn apply_movement(&mut self, dt: f32) {
        let dir = movement_dir(&self.input);
        if dir != Vec2::ZERO {
            // Normalize so diagonal movement isn't faster than the axes.
            self.player_pos += dir.normalize() * SPEED * dt;
        }
    }

    /// Zoom while `+` / `-` is held (a gentle per-frame factor feels smooth).
    fn apply_zoom(&mut self) {
        if self.input.is_held(Key::Plus) {
            self.camera.zoom_by(ZOOM_STEP);
        }
        if self.input.is_held(Key::Minus) {
            self.camera.zoom_by(1.0 / ZOOM_STEP);
        }
    }
}

/// The unit grid-space direction implied by the held movement keys: W/Up is
/// `+y`, S/Down is `-y`, D/Right is `+x`, A/Left is `-x`. Zero when idle or when
/// opposing keys cancel; callers normalize a nonzero result.
fn movement_dir(input: &InputState) -> Vec2 {
    let mut dir = Vec2::ZERO;
    if input.is_held(Key::W) || input.is_held(Key::Up) {
        dir.y += 1.0;
    }
    if input.is_held(Key::S) || input.is_held(Key::Down) {
        dir.y -= 1.0;
    }
    if input.is_held(Key::D) || input.is_held(Key::Right) {
        dir.x += 1.0;
    }
    if input.is_held(Key::A) || input.is_held(Key::Left) {
        dir.x -= 1.0;
    }
    dir
}

/// Build an actor's `FHex` from a grid-space position, lifted by [`ACTOR_LIFT`]
/// so the sprite draws above its own flat tile.
///
/// `Vec2::ONE` is the hex scale — one hex step per grid unit — matching the
/// renderer's tile scale, so the `Vec2 → FHex → Vec2` round-trip is identity.
fn actor_fhex(pos: Vec2) -> FHex {
    FHex::from_vec2(pos, Vec2::ONE) + FHex::new(0.0, 0.0, ACTOR_LIFT)
}

/// Spawn the player: a bright, always-visible actor at `pos`.
fn spawn_player(world: &mut World, pos: Vec2) -> Entity {
    let entity = world.spawn();
    world.insert(entity, Player);
    world.insert(entity, actor_fhex(pos));
    world.insert(entity, Sprite::new(PLAYER_TINT));
    world.insert(entity, Visibility::Always);
    entity
}

/// Spawn the stationary demo NPC: an `Occludable` actor placed on the far side
/// of the raised central cluster, so the cluster hides it (the counterpoint to
/// the player's X-ray). Occludable is the default, so no `Visibility` is added.
fn spawn_npc(world: &mut World) {
    let entity = world.spawn();
    world.insert(entity, actor_fhex(NPC_POS));
    world.insert(entity, Sprite::new(NPC_TINT));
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
