//! The Isomancy demo game - layer 4, the composition root.
//!
//! For M4 the scene becomes a small 3D world of flat-shaded meshes: a hex-slab
//! terrain patch with a raised central cluster, a few free-standing shapes (a
//! house, a cylinder, a sphere), a player [`Prism`](isomancy::render::ShapeKind)
//! that glides across the field under a mouse-aimed
//! [`Marker`](isomancy::render::ShapeKind), a stationary NPC, and a following
//! pan/zoom camera. It builds the scene as entities in the [`World`] (tiles and
//! actors both carry a [`WorldPoint`] and a [`Shape`]. Each frame steps the game
//! with [`Game::update`].
//!
//! Controls: **WASD** or the **arrow keys** move the player. Speed is normalized
//! and scaled by the frame delta `dt`, so diagonals aren't faster. The **mouse**
//! aims the player and its marker. The **wheel** zooms the camera, as do the
//! `+`/`-` keys. The player has [`Visibility::Always`], so raised tiles that would
//! cover it fade to a translucent ghost. For now, the NPC shares the same
//! visibility as the player, until line-of-sight is implemented.
//!
//! Objects and actors rest on the terrain surface automatically (the renderer
//! lifts each by its hex height `h`), so everything on flat ground uses `h = 0`.
//!
//! Everything reaches the engine through the `isomancy` facade.

use isomancy::app::{self, Game};
use isomancy::core::ecs::{Entity, World};
use isomancy::math::{
    consts::{FRAC_PI_4, FRAC_PI_6},
    ConstZero, HexSpace2D, Vector,
};
use isomancy::render::{
    surface_height, Facing, Shape, ShapeKind, Visibility, WorldPoint, WorldVector,
};
use isomancy::subsys::input::{InputState, Key};

/// Radius of the hexagonal map, in tiles from the center.
const MAP_RADIUS: i32 = 6;

/// How fast the player moves, in world space units per second.
const SPEED: f32 = 4.0;

/// Per-frame zoom multiplier while `-` is held (`+` uses its reciprocal).
/// A gentle factor makes held-key zoom feel smooth rather than jumpy.
const ZOOM_STEP: f32 = 1.001;

/// Zoom multiplier applied per wheel notch (its reciprocal per reverse notch);
/// raised to the scroll amount so a fast flick zooms proportionally more.
const ZOOM_PER_NOTCH: f32 = 0.95;

/// How far the cursor must be from the player to aim, in world space units. Any
/// closer, the direction would only be noise.
const MIN_AIM_DISTANCE: f32 = 1e-3;

/// The player's starting world-space position (the map origin).
const PLAYER_START: WorldPoint = WorldPoint::ZERO;

/// The NPC's world-space position - a few tiles up/back (larger grid Y) so the
/// raised central cluster sits between it and the viewer.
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

/// The house's yaw, so it faces the viewer at a pleasant angle.
const HOUSE_YAW: f32 = FRAC_PI_6;

fn main() -> Result<(), app::AppError> {
    app::run::<Demo>("Isomancy - WASD/arrows move, mouse aims, wheel zooms")
}

/// Marker component tagging the player entity (kept for game-side queries).
struct Player;

/// The demo game state.
///
/// Contains a player character with its marker and position.
struct Demo {
    /// The player entity, so its `Vector` and `Facing` can be rewritten each frame.
    player: Entity,
    /// The aim marker entity, kept at the player and rotated toward the cursor.
    marker: Entity,
    /// The player's continuous world-space position (the source of truth; the
    /// entity's `Point` is derived from it each frame).
    player_pos: WorldPoint,
}

impl Game for Demo {
    fn new(context: &mut app::Context) -> Self {
        let mut world = build_scene();
        spawn_objects(&mut world);
        spawn_npc(&mut world);
        let player = spawn_player(&mut world, PLAYER_START);
        let marker = spawn_marker(&mut world, PLAYER_START);
        context.world = world;
        Self {
            player,
            marker,
            player_pos: PLAYER_START,
        }
    }

    fn update(&mut self, context: &mut app::Context, dt: f32) {
        self.apply_movement(context, dt);
        apply_wheel_zoom(context);
        apply_key_zoom(context);
        self.sync_actor_positions(context);
        context.camera.look_at(self.player_pos);
        self.aim_at_cursor(context);
    }
}

fn apply_key_zoom(context: &mut app::Context) {
    if context.input.is_held(Key::Plus) {
        context.camera.zoom_by(1.0 / ZOOM_STEP);
    }
    if context.input.is_held(Key::Minus) {
        context.camera.zoom_by(ZOOM_STEP);
    }
}

fn apply_wheel_zoom(context: &mut app::Context) {
    let s = context.input.scroll();
    if s != 0.0 {
        context.camera.zoom_by(ZOOM_PER_NOTCH.powf(s));
    }
}

fn set_facing(context: &mut app::Context, entity: Entity, yaw: f32) {
    if let Some(facing) = context.world.get_mut::<Facing>(entity) {
        *facing = Facing(yaw);
    }
}

impl Demo {
    /// Integrate the held movement keys into the player's position.
    fn apply_movement(&mut self, context: &app::Context, dt: f32) {
        let dir = movement_dir(&context.input);
        if dir != WorldVector::ZERO {
            // Normalize so diagonal movement isn't faster than the axes.
            self.player_pos += dir.normalize() * SPEED * dt;
        }
    }

    /// Copy the player's position onto the player and marker `Point`s (the marker
    /// rides along at the player's feet).
    fn sync_actor_positions(&mut self, context: &mut app::Context) {
        let player_pos = self.player_pos;
        if let Some(pos) = context.world.get_mut::<WorldPoint>(self.player) {
            *pos = player_pos;
        }
        if let Some(pos) = context.world.get_mut::<WorldPoint>(self.marker) {
            *pos = player_pos;
        }
    }

    /// Point the player and marker toward the ground under the cursor. They keep
    /// their facing while the cursor is on the player or has not been seen yet.
    fn aim_at_cursor(&mut self, context: &mut app::Context) {
        let Some(px) = context.input.cursor() else {
            return;
        };
        let (point, ray) = context.camera.pixel_to_world(px);
        if let Some(yaw) = aim_yaw(&self.player_pos, point, ray) {
            set_facing(context, self.player, yaw);
            set_facing(context, self.marker, yaw);
        }
    }
}

/// The yaw from `player` to the visible ground under the cursor, or `None` if the
/// cursor is on the player and there is no direction to aim in.
///
/// The cursor's line of sight passes through `point` along `ray`, as returned by
/// [`Camera::pixel_to_world`](isomancy::render::Camera::pixel_to_world).
/// The ground is drawn at its [`surface_height`], not at the player's hex height,
/// so follow the line to that height first.
fn aim_yaw(player: &WorldPoint, point: WorldPoint, ray: WorldVector) -> Option<f32> {
    let rise = surface_height(player.z()) - point.z();
    let offset = point + (rise / ray.z()) * ray - *player;
    let ground_offset = Vector::<HexSpace2D, 2>::new(offset.x(), offset.y());
    (ground_offset.length() > MIN_AIM_DISTANCE).then(|| ground_offset.to_angle())
}

/// The world-space direction implied by the held movement keys: W/Up is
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
        dir += WorldVector::new(1.0, 0.0, 0.0);
    }
    if input.is_held(Key::A) || input.is_held(Key::Left) {
        dir -= WorldVector::new(1.0, 0.0, 0.0);
    }
    dir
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

/// Spawn the stationary demo NPC: a prism placed on the far side of the raised
/// central cluster.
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
