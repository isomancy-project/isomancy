//! The Isomancy demo game - layer 3, the composition root.
//!
//! For M4 the scene becomes a small 3D world of flat-shaded meshes: a hex-slab
//! terrain patch with a raised central cluster, a few free-standing shapes (a
//! house, a cylinder, a sphere), a player [`Prism`](isomancy::render::ShapeKind)
//! that glides across the field under a mouse-aimed [`Marker`], a stationary NPC
//! that demonstrates honest occlusion, and a following pan/zoom camera. It owns
//! the `winit` event loop and window (architecture rule 5), builds the scene as
//! entities in the `core` `World` (tiles carry an `IHex` position and a
//! [`Shape`](isomancy::render::Shape); actors carry an `FHex` position instead),
//! and each frame steps the game then hands the `World` plus a
//! [`Camera`](isomancy::render::Camera) to the renderer.
//!
//! Controls: **WASD** or the **arrow keys** move the player (speed scaled by the
//! frame delta, so diagonals aren't faster); the **mouse** aims the player and
//! its marker; the **wheel** zooms the camera, as do the `+`/`-` keys. The
//! player has [`Visibility::Always`], so raised tiles that would cover it fade to
//! a translucent ghost; the NPC is left [`Occludable`](isomancy::render::Visibility::Occludable),
//! so the raised central cluster simply hides it - the contrast is the point.
//!
//! Objects and actors rest on the terrain surface automatically (the renderer
//! lifts each by its hex height `h`), so everything on flat ground uses `h = 0`.
//!
//! Everything reaches the engine through the `isomancy` facade; nothing here
//! names `wgpu` - the renderer keeps GPU types behind its own API.

use std::f32::consts::FRAC_PI_4;
use std::sync::Arc;

use isomancy::core::ecs::{Entity, World};
use isomancy::core::math::{ConstZero, HexSpace2D, Vector};
use isomancy::core::time::Clock;
use isomancy::render::{
    surface_height, Camera, Facing, Renderer, RendererError, Shape, ShapeKind, Visibility,
    WorldPoint, WorldVector,
};
use isomancy::subsys::input::{InputState, Key};
use winit::application::ApplicationHandler;
use winit::event::{MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Radius of the hexagonal map, in tiles from the center.
const MAP_RADIUS: i32 = 6;

/// How fast the player moves, in grid units per second.
const SPEED: f32 = 4.0;

/// Per-frame zoom multiplier while `-` is held (`+` uses its reciprocal).
/// A gentle factor makes held-key zoom feel smooth rather than jumpy.
const ZOOM_STEP: f32 = 1.001;

/// Zoom multiplier applied per wheel notch (its reciprocal per reverse notch);
/// raised to the scroll amount so a fast flick zooms proportionally more.
const ZOOM_PER_NOTCH: f32 = 0.95;

/// How far the cursor must be from the player to aim, in grid units. Any closer,
/// the direction would only be noise.
const MIN_AIM_DISTANCE: f32 = 1e-3;

/// Pixels of high-resolution (`PixelDelta`) scroll treated as one wheel notch,
/// so trackpads and classic wheels feel roughly alike.
const PIXELS_PER_LINE: f32 = 60.0;

/// The player's starting grid-space position (the map origin).
const PLAYER_START: WorldPoint = WorldPoint::ZERO;

/// The NPC's grid-space position - a few tiles up/back (larger grid Y) so the
/// raised central cluster sits between it and the viewer and hides it.
const NPC_POS: WorldPoint = WorldPoint::new(0.0, 3.0, 0.0);

/// The player's color: a bright magenta that reads against the cool/gold tiles.
const PLAYER_COLOR: [f32; 4] = [1.0, 0.15, 0.85, 1.0];

/// The NPC's color: a warm orange, distinct from both the player and the tiles.
const NPC_COLOR: [f32; 4] = [0.9, 0.35, 0.1, 1.0];

/// The aim marker's color: a bright yellow gizmo that stands out on any tile.
const MARKER_COLOR: [f32; 4] = [1.0, 0.95, 0.2, 1.0];

/// The demo house's color: a deep terracotta red.
const HOUSE_COLOR: [f32; 4] = [0.75, 0.20, 0.20, 1.0];

/// The demo cylinder's color: a clear sky blue.
const CYLINDER_COLOR: [f32; 4] = [0.30, 0.60, 0.85, 1.0];

/// The demo sphere's color: a soft violet.
const SPHERE_COLOR: [f32; 4] = [0.60, 0.30, 0.80, 1.0];

/// The house's yaw, so its gable ridge faces the viewer at a pleasant angle.
const HOUSE_YAW: f32 = std::f32::consts::FRAC_PI_4;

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
    /// The player entity, so its `Vector` and `Facing` can be rewritten each frame.
    player: Entity,
    /// The aim marker entity, kept at the player and rotated toward the cursor.
    marker: Entity,
    /// The player's continuous grid-space position (the source of truth; the
    /// entity's `Point` is derived from it each frame).
    player_pos: WorldPoint,
    /// Last-known surface size in physical pixels, for cursor unprojection.
    size: (u32, u32),
}

impl App {
    fn new() -> Self {
        let mut world = build_scene();
        spawn_objects(&mut world);
        spawn_npc(&mut world);
        let player = spawn_player(&mut world, PLAYER_START);
        let marker = spawn_marker(&mut world, PLAYER_START);
        Self {
            window: None,
            renderer: None,
            world,
            camera: Camera::new(),
            input: InputState::new(),
            clock: Clock::new(),
            player,
            marker,
            player_pos: PLAYER_START,
            size: (1, 1),
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` can fire again (e.g. on Android); build the window once.
        if self.window.is_some() {
            return;
        }
        let title = "Isomancy - WASD/arrows move, mouse aims, wheel zooms";
        let attributes = Window::default_attributes().with_title(title);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                eprintln!("failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };

        let inner = window.inner_size();
        self.size = (inner.width.max(1), inner.height.max(1));
        match Renderer::new(window.clone(), &mut self.camera) {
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
                self.size = (size.width.max(1), size.height.max(1));
                self.camera.update_window_size(self.size);
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => self.input.process_key(&event),
            WindowEvent::CursorMoved { position, .. } => {
                self.input.set_cursor(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseWheel { delta, .. } => self.input.add_scroll(scroll_scalar(delta)),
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
            renderer.render(&self.world, &mut self.camera)?;
        }
        Ok(())
    }

    /// Advance the game by `dt` seconds: move the player, apply zoom, sync the
    /// player and marker positions, follow with the camera, and aim at the cursor.
    fn step(&mut self, dt: f32) {
        self.apply_movement(dt);
        self.apply_wheel_zoom();
        self.apply_key_zoom();
        self.sync_actor_positions();
        // Move the camera first, so the cursor is unprojected with the view that
        // is about to be drawn.
        self.camera.look_at(self.player_pos);
        self.aim_at_cursor();
    }

    /// Integrate the held movement keys into the player's grid position.
    fn apply_movement(&mut self, dt: f32) {
        let dir = movement_dir(&self.input);
        if dir != WorldVector::ZERO {
            // Normalize so diagonal movement isn't faster than the axes.
            self.player_pos += dir.normalize() * SPEED * dt;
        }
    }

    /// Zoom by the accumulated wheel scroll this frame (nothing if it was zero).
    fn apply_wheel_zoom(&mut self) {
        let s = self.input.scroll();
        if s != 0.0 {
            self.camera.zoom_by(ZOOM_PER_NOTCH.powf(s));
        }
    }

    /// Zoom while `+` / `-` is held (a gentle per-frame factor feels smooth).
    fn apply_key_zoom(&mut self) {
        if self.input.is_held(Key::Plus) {
            self.camera.zoom_by(1.0 / ZOOM_STEP);
        }
        if self.input.is_held(Key::Minus) {
            self.camera.zoom_by(ZOOM_STEP);
        }
    }

    /// Copy the player's grid position onto the player and marker `Point`s (the
    /// marker rides along at the player's feet).
    fn sync_actor_positions(&mut self) {
        let fhex = self.player_pos;
        if let Some(pos) = self.world.get_mut::<WorldPoint>(self.player) {
            *pos = fhex;
        }
        if let Some(pos) = self.world.get_mut::<WorldPoint>(self.marker) {
            *pos = fhex;
        }
    }

    /// Point the player and marker toward the ground under the cursor. They keep
    /// their facing while the cursor is on the player or has not been seen yet.
    fn aim_at_cursor(&mut self) {
        let Some(px) = self.input.cursor() else {
            return;
        };
        let (point, ray) = self.camera.pixel_to_world(px);
        if let Some(yaw) = aim_yaw(&self.player_pos, point, ray) {
            self.set_facing(self.player, yaw);
            self.set_facing(self.marker, yaw);
        }
    }

    /// Overwrite an entity's `Facing` yaw, if it has one.
    fn set_facing(&mut self, entity: Entity, yaw: f32) {
        if let Some(facing) = self.world.get_mut::<Facing>(entity) {
            *facing = Facing(yaw);
        }
    }
}

/// The yaw from `player` to the visible ground under the cursor, or `None` if the
/// cursor is on the player and there is no direction to aim in.
///
/// The cursor's line of sight passes through `point` along `ray`, as returned by
/// [`Camera::pixel_to_world`]. The ground is drawn at its [`surface_height`], not
/// at the player's hex height, so follow the line to that height first.
fn aim_yaw(player: &WorldPoint, point: WorldPoint, ray: WorldVector) -> Option<f32> {
    let rise = surface_height(player.z()) - point.z();
    let offset = point + (rise / ray.z()) * ray - *player;
    let ground_offset = Vector::<HexSpace2D, 2>::new(offset.x(), offset.y());
    (ground_offset.length() > MIN_AIM_DISTANCE).then(|| ground_offset.to_angle())
}

/// The unit grid-space direction implied by the held movement keys: W/Up is
/// `+y`, S/Down is `-y`, D/Right is `+x`, A/Left is `-x`. Zero when idle or when
/// opposing keys cancel; callers normalize a nonzero result.
fn movement_dir(input: &InputState) -> WorldVector {
    let mut dir = WorldVector::ZERO;
    if input.is_held(Key::W) || input.is_held(Key::Up) {
        dir += WorldVector::new(1.0, 2.0, 0.0);
    }
    if input.is_held(Key::S) || input.is_held(Key::Down) {
        dir -= WorldVector::new(1.0, 2.0, 0.0);
    }
    if input.is_held(Key::D) || input.is_held(Key::Right) {
        dir += WorldVector::new(2.0, 0.0, 0.0);
    }
    if input.is_held(Key::A) || input.is_held(Key::Left) {
        dir -= WorldVector::new(2.0, 0.0, 0.0);
    }
    dir
}

/// Reduce a `winit` scroll delta to one signed scalar in wheel-notch units.
fn scroll_scalar(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(p) => p.y as f32 / PIXELS_PER_LINE,
    }
}

/// Spawn the player: a bright, always-visible, cursor-aimed prism at `pos`.
fn spawn_player(world: &mut World, pos: WorldPoint) -> Entity {
    let entity = world.spawn();
    world.insert(entity, Player);
    world.insert(entity, pos);
    world.insert(entity, Shape::new(ShapeKind::Prism, PLAYER_COLOR));
    world.insert(entity, Visibility::Always);
    world.insert(entity, Facing(0.0));
    entity
}

/// Spawn the aim marker: a flat gizmo that tracks the player and points at the
/// cursor each frame.
fn spawn_marker(world: &mut World, pos: WorldPoint) -> Entity {
    let entity = world.spawn();
    world.insert(entity, pos);
    world.insert(entity, Shape::new(ShapeKind::Marker, MARKER_COLOR));
    world.insert(entity, Visibility::Always);
    world.insert(entity, Facing(0.0));
    entity
}

/// Spawn the stationary demo NPC: an `Occludable` prism placed on the far side
/// of the raised central cluster, so the cluster hides it (the counterpoint to
/// the player's ghost). Occludable is the default, so no `Visibility` is added.
fn spawn_npc(world: &mut World) {
    let entity = world.spawn();
    world.insert(entity, NPC_POS);
    world.insert(entity, Shape::new(ShapeKind::Prism, NPC_COLOR));
    world.insert(entity, Visibility::Always);
    world.insert(entity, Facing(FRAC_PI_4));
}

/// Scatter the free-standing demo shapes across the flat field (`h = 0`), spread
/// around the mid-ring and clear of the raised central cluster so each reads.
fn spawn_objects(world: &mut World) {
    spawn_object(
        world,
        WorldPoint::new(4.0, 0.0, 0.0),
        ShapeKind::House,
        HOUSE_COLOR,
        Some(HOUSE_YAW),
    );
    spawn_object(
        world,
        WorldPoint::new(-3.0, 4.0, 0.0),
        ShapeKind::Cylinder,
        CYLINDER_COLOR,
        None,
    );
    spawn_object(
        world,
        WorldPoint::new(0.0, -4.0, 0.0),
        ShapeKind::Sphere,
        SPHERE_COLOR,
        None,
    );
}

/// Spawn one free-standing shape at `hex`, optionally yawed by `facing`.
fn spawn_object(
    world: &mut World,
    hex: WorldPoint,
    kind: ShapeKind,
    color: [f32; 4],
    facing: Option<f32>,
) {
    let entity = world.spawn();
    world.insert(entity, hex);
    world.insert(entity, Shape::new(kind, color));
    if let Some(yaw) = facing {
        world.insert(entity, Facing(yaw));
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
            world.insert(entity, WorldPoint::new(q as f32, r as f32, height as f32));
            world.insert(
                entity,
                Shape::new(ShapeKind::HexSlab, tile_tint(q, r, raised)),
            );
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

#[cfg(test)]
mod tests;
