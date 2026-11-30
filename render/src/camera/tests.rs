//! Tests for the camera's projection and cursor unprojection; no GPU needed.
//!
//! Clip space is `wgpu`'s: x right and y up in `[-1, 1]`, and depth in `[0, 1]`
//! growing away from the viewer.

use isomancy_core::math::{OrthSpace, Vector};

use super::*;

type Reference = Vector<OrthSpace<3>, 3>;

const EPS: f32 = 1e-4;

/// A non-square window, so mixed-up axes show.
const WINDOW: (u32, u32) = (1600, 900);

fn from_reference(x: f32, y: f32, z: f32) -> WorldVector {
    Transform::<OrthSpace<3>, WorldSpace, 3, 3>::new(Matrix::IDENTITY).dot(&Reference::new(x, y, z))
}

/// A camera looking at an off-origin, raised point.
fn camera(window: (u32, u32), zoom: f32) -> Camera {
    let mut camera = Camera::new();
    camera.look_at(WorldPoint::new(3.0, 2.0, 1.5));
    camera.zoom_by(zoom);
    camera.update_window_size(window);
    camera
}

/// Cameras covering wide, tall and square windows and the whole zoom range.
fn cameras() -> Vec<Camera> {
    let windows = [WINDOW, (900, 1600), (800, 800)];
    let zooms = [0.1, 1.0, 10.0];
    windows
        .into_iter()
        .flat_map(|window| zooms.map(|zoom| camera(window, zoom)))
        .collect()
}

fn project(camera: &Camera, p: WorldPoint) -> [f32; 3] {
    let point = Matrix::<4, 1>::new([[p.x(), p.y(), p.z(), 1.0]]);
    let [x, y, z, w] = camera.view_proj().dot(&point)[0];
    assert_eq!(1.0, w, "the projection is orthographic");
    [x, y, z]
}

fn unproject(camera: &Camera, px: (f32, f32)) -> (WorldPoint, WorldVector) {
    camera.pixel_to_world(px)
}

/// Pixels across the window, each with its clip-space `(x, y)`.
fn pixels(camera: &Camera) -> Vec<((f32, f32), [f32; 2])> {
    let (w, h) = camera.wsize;
    let steps = [0.0, 0.25, 0.5, 1.0];
    steps
        .into_iter()
        .flat_map(|u| steps.map(|v| ((u * w, v * h), [2.0 * u - 1.0, 1.0 - 2.0 * v])))
        .collect()
}

#[track_caller]
fn assert_close<const N: usize>(expected: [f32; N], actual: [f32; N]) {
    let close = expected
        .iter()
        .zip(&actual)
        .all(|(e, a)| (e - a).abs() < EPS);
    assert!(close, "\nexpected: {expected:?}\n  actual: {actual:?}");
}

// Projection

#[test]
fn look_at_point_is_centered_halfway_into_the_depth_range() {
    for camera in cameras() {
        assert_close([0.0, 0.0, 0.5], project(&camera, camera.look_at));
    }
}

#[test]
fn axes_project_to_a_true_isometric_view() {
    let camera = camera(WINDOW, 1.0);
    let offset = |x, y, z| project(&camera, camera.look_at + from_reference(x, y, z));
    let up = 2.0 / BASE_VIEW_HEIGHT;
    let depth = 0.5 / (BASE_VIEW_HEIGHT + DEPTH_MARGIN);
    let right = up * 900.0 / 1600.0;

    assert_close([right, 0.0, 0.5], offset(1.0, 0.0, 0.0));
    // Farther along the ground is higher on screen and deeper.
    let ground = [0.0, up * ISO_GROUND, 0.5 + depth * ISO_HEIGHT];
    assert_close(ground, offset(0.0, 1.0, 0.0));
    // Taller is higher on screen and closer.
    let height = [0.0, up * ISO_HEIGHT, 0.5 - depth * ISO_GROUND];
    assert_close(height, offset(0.0, 0.0, 1.0));
}

#[test]
fn zoom_scales_how_much_of_the_world_is_visible() {
    for zoom in [0.5, 1.0, 2.0] {
        let camera = camera(WINDOW, zoom);
        let half_width = 0.5 * BASE_VIEW_HEIGHT * zoom * 1600.0 / 900.0;
        let edge = camera.look_at + from_reference(half_width, 0.0, 0.0);
        assert_close([1.0, 0.0, 0.5], project(&camera, edge));
    }
}

#[test]
fn zoom_is_clamped() {
    let mut camera = Camera::new();
    camera.zoom_by(1e6);
    assert_eq!(10.0, camera.zoom);
    camera.zoom_by(1e-6);
    assert_eq!(0.1, camera.zoom);
}

#[test]
fn visible_ground_stays_inside_the_depth_range() {
    for camera in cameras() {
        for (px, _) in pixels(&camera) {
            let (ground, _) = unproject(&camera, px);
            let [_, _, depth] = project(&camera, ground);
            assert!((0.1..0.9).contains(&depth), "{px:?}: {depth}");
        }
    }
}

#[test]
fn tall_geometry_is_not_clipped_at_any_zoom() {
    for camera in cameras() {
        for (px, _) in pixels(&camera) {
            // Follow the view ray to the point 8 units up that is drawn at `px`.
            let (ground, ray) = unproject(&camera, px);
            let [_, _, depth] = project(&camera, ground + (8.0 / ray.z()) * ray);
            assert!((0.0..=1.0).contains(&depth), "{px:?}: {depth}");
        }
    }
}

// Unprojection

#[test]
fn unprojected_pixels_project_back_to_themselves() {
    for camera in cameras() {
        for (px, expected) in pixels(&camera) {
            let (ground, _) = unproject(&camera, px);
            let [x, y, _] = project(&camera, ground);
            assert_close(expected, [x, y]);
        }
    }
}

#[test]
fn unprojected_points_lie_at_the_height_of_the_look_at_point() {
    for camera in cameras() {
        for (px, _) in pixels(&camera) {
            let (ground, _) = unproject(&camera, px);
            assert_close([camera.look_at.z()], [ground.z()]);
        }
    }
}

#[test]
fn view_ray_is_a_unit_vector_toward_the_viewer() {
    let camera = camera(WINDOW, 1.0);
    let (ground, ray) = unproject(&camera, (400.0, 700.0));
    let [x, y, depth] = project(&camera, ground);
    let [ray_x, ray_y, ray_depth] = project(&camera, ground + ray);

    assert_close([1.0], [ray.length()]);
    assert_close([x, y], [ray_x, ray_y]);
    assert!(ray_depth < depth, "{ray_depth} is not closer than {depth}");
}

#[test]
fn new_camera_can_unproject_right_away() {
    let camera = Camera::new();
    let (ground, _) = unproject(&camera, (0.5, 0.5));
    assert_close([0.0; 3], ground.into());
}

#[test]
fn resizing_updates_the_unprojection() {
    let mut camera = camera((800, 800), 1.0);
    camera.update_window_size(WINDOW);

    let (ground, _) = unproject(&camera, (1600.0, 450.0));
    let half_width = 0.5 * BASE_VIEW_HEIGHT * 1600.0 / 900.0;
    let expected = camera.look_at + from_reference(half_width, 0.0, 0.0);
    assert_close(expected.into(), ground.into());
}

#[test]
fn panning_moves_the_look_at_point() {
    let mut panned = camera(WINDOW, 1.0);
    let target = panned.look_at + WorldVector::new(-1.0, 4.0, 0.5);
    panned.pan(WorldVector::new(-1.0, 4.0, 0.5));

    assert_close([0.0, 0.0, 0.5], project(&panned, target));
    let (ground, _) = unproject(&panned, (800.0, 450.0));
    assert_close(target.into(), ground.into());
}
