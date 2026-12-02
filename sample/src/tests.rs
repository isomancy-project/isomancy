//! Tests for the game rules that need neither a window nor a GPU.

use isomancy::math::consts::{FRAC_PI_4, TAU};
use isomancy::math::{Dot, Matrix, OrthSpace, Transform, Vector};
use isomancy::render::{surface_height, Camera};
use isomancy::setup::WorldSpace;

use super::*;

const EPS: f32 = 1e-4;

/// Where the player may stand: at the start (the origin), away from it, and on
/// raised ground.
const PLAYERS: [WorldPoint; 3] = [
    PLAYER_START,
    WorldPoint::new(3.0, -2.0, 0.0),
    WorldPoint::new(-1.0, 4.0, 2.0),
];

/// The visible ground at `player`, moved by `(x, y)` in reference coordinates.
fn ground_near(player: &WorldPoint, x: f32, y: f32) -> WorldPoint {
    let offset = Transform::<OrthSpace<3>, WorldSpace, 3, 3>::new(Matrix::IDENTITY).dot(&Vector::<
        OrthSpace<3>,
        3,
    >::new(
        x, y, 0.0,
    ));
    WorldPoint::new(player.x(), player.y(), surface_height(player.z())) + offset
}

/// The direction toward the viewer, which is the same for every pixel.
fn view_ray() -> WorldVector {
    Camera::new().pixel_to_world((0.0, 0.0)).1
}

#[test]
fn aim_points_from_the_player_to_the_visible_ground_under_the_cursor() {
    let ray = view_ray();
    for player in PLAYERS {
        for i in 0..8 {
            let expected = i as f32 * FRAC_PI_4;
            let (sin, cos) = expected.sin_cos();
            let target = ground_near(&player, 2.0 * cos, 2.0 * sin);
            // Any point on the line of sight stands for the same pixel.
            for distance in [-3.0, 0.0, 5.0] {
                let yaw = aim_yaw(&player, target + distance * ray, ray);
                let yaw = yaw.expect("the cursor is away from the player");
                let error = (yaw - expected).rem_euclid(TAU);
                let is_close = error < EPS || TAU - error < EPS;
                assert!(is_close, "{player:?}: expected {expected}, got {yaw}");
            }
        }
    }
}

#[test]
fn aim_has_no_direction_with_the_cursor_on_the_player() {
    let ray = view_ray();
    for player in PLAYERS {
        let feet = ground_near(&player, 0.0, 0.0);
        assert_eq!(None, aim_yaw(&player, feet + 2.0 * ray, ray));
    }
}
