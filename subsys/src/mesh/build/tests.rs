//! Tests for the mesh tools, on small hand-made inputs.

use std::cmp::Ordering;

use isomancy_core::{WorldPoint, WorldVector};
use isomancy_math::{
    consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU},
    Dot,
};

use super::{fill_loop, BuildError, Triangle};
use crate::mesh::tests::{
    assert_approx, assert_closed, faces, signed_volume, to_reference, Reference, EPS,
};
use crate::mesh::{from_reference, Mesh, Vertex};

fn build(triangles: &[Triangle], points: &[WorldPoint], smooth_angle: f32) -> Mesh {
    Mesh::from_triangles(triangles, points, smooth_angle).expect("valid triangles")
}

/// Two triangles that meet at a right angle along the edge `0 -> 1` on the x
/// axis: one faces `+z`, the other `-y`. Each has the area 0.5.
fn fold() -> ([WorldPoint; 4], [Triangle; 2]) {
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
        from_reference(0.0, 0.0, -1.0),
    ];
    (points, [[0, 1, 2], [1, 0, 3]])
}

/// The corners of a square of half-width `s` on the ground, counter-clockwise
/// seen from `+z`.
fn square(s: f32) -> [WorldPoint; 4] {
    let corner = |x: f32, y: f32| from_reference(x, y, 0.0);
    [corner(-s, -s), corner(s, -s), corner(s, s), corner(-s, s)]
}

/// A flat 4 × 4 square (corners 0-3) around a 2 × 2 hole (corners 4-7), facing
/// `+z`.
fn ring() -> (Vec<WorldPoint>, Mesh) {
    let points = [square(2.0), square(1.0)].concat();
    let triangles: Vec<Triangle> = (0..4)
        .flat_map(|i| {
            let next = (i + 1) % 4;
            [[i, next, next + 4], [i, next + 4, i + 4]]
        })
        .collect();
    let mesh = build(&triangles, &points, 0.0);
    (points, mesh)
}

/// Two triangles facing `+z` that touch only at the origin. `angle` turns the
/// pair about the origin.
fn touching_triangles(angle: f32) -> ([WorldPoint; 5], Mesh) {
    let at = |x: f32, y: f32| {
        let (sin, cos) = angle.sin_cos();
        from_reference(x * cos - y * sin, x * sin + y * cos, 0.0)
    };
    let points = [
        at(0.0, 0.0),
        at(1.0, 0.0),
        at(1.0, 1.0),
        at(-1.0, 0.0),
        at(-1.0, -1.0),
    ];
    let mesh = build(&[[0, 1, 2], [0, 3, 4]], &points, 0.0);
    (points, mesh)
}

/// The order the loops are given in: a loop starts at its smallest point,
/// comparing world coordinates `x`, then `y`, then `z`, and the loops are
/// sorted by their first point.
fn compare_points(a: &WorldPoint, b: &WorldPoint) -> Ordering {
    let coords = |p: &WorldPoint| [p.x(), p.y(), p.z()];
    coords(a)
        .partial_cmp(&coords(b))
        .expect("finite coordinates")
}

fn canonical(mut loops: Vec<Vec<WorldPoint>>) -> Vec<Vec<WorldPoint>> {
    for points in &mut loops {
        let smallest = (0..points.len())
            .min_by(|&i, &j| compare_points(&points[i], &points[j]))
            .expect("a loop has points");
        points.rotate_left(smallest);
    }
    loops.sort_by(|a, b| compare_points(&a[0], &b[0]));
    loops
}

/// The normal of the vertex at `position` in reference coordinates.
fn normal_at(mesh: &Mesh, position: Reference) -> Reference {
    let is_at = |v: &&Vertex| (to_reference(&v.position) - position).length() < EPS;
    let vertex = mesh
        .vertices()
        .iter()
        .find(is_at)
        .expect("a vertex at the position");
    to_reference(&vertex.direction.normalize())
}

#[track_caller]
fn assert_reference(expected: [f32; 3], actual: Reference, what: &str) {
    for (axis, expected) in expected.into_iter().enumerate() {
        assert_approx(expected, actual[axis], &format!("{what}, axis {axis}"));
    }
}

// From triangles

#[test]
fn from_triangles_shades_flat_at_angle_zero() {
    let (points, triangles) = fold();
    let mesh = build(&triangles, &points, 0.0);

    assert_eq!(6, mesh.vertices().len());
    assert_eq!(6, mesh.indices().len());
    for face in faces(&mesh) {
        let expected = face.winding_normal().normalize();
        for normal in face.normals {
            assert_approx(1.0, normal.dot(&expected), "face normal");
        }
    }
}

#[test]
fn from_triangles_keeps_edges_sharper_than_the_smooth_angle() {
    let (points, triangles) = fold();
    let mesh = build(&triangles, &points, 0.9 * FRAC_PI_2);
    assert_eq!(6, mesh.vertices().len());
}

#[test]
fn from_triangles_shares_vertices_below_the_smooth_angle() {
    let (points, triangles) = fold();
    let mesh = build(&triangles, &points, 1.1 * FRAC_PI_2);

    assert_eq!(4, mesh.vertices().len());
    assert_eq!(6, mesh.indices().len());
    // Both triangles have the same angle at each shared corner, so the shared
    // normals bisect the fold.
    let bisector = [0.0, -FRAC_1_SQRT_2, FRAC_1_SQRT_2];
    let at = |x, y, z| normal_at(&mesh, Reference::new(x, y, z));
    assert_reference(bisector, at(0.0, 0.0, 0.0), "shared corner");
    assert_reference(bisector, at(1.0, 0.0, 0.0), "shared corner");
    assert_reference([0.0, 0.0, 1.0], at(0.0, 1.0, 0.0), "upper corner");
    assert_reference([0.0, -1.0, 0.0], at(0.0, 0.0, -1.0), "lower corner");
}

#[test]
fn from_triangles_weighs_normals_by_the_corner_angle() {
    // Two rectangles of different size meet at a right angle along the edge
    // 0 -> 1. At each end, the diagonal gives one of them two triangles and the
    // other one. Both still fill 90° there, so the normals bisect the fold.
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(1.0, 2.0, 0.0),
        from_reference(0.0, 2.0, 0.0),
        from_reference(0.0, 0.0, -1.0),
        from_reference(1.0, 0.0, -1.0),
    ];
    let triangles = [[0, 1, 2], [0, 2, 3], [1, 0, 4], [1, 4, 5]];
    let mesh = build(&triangles, &points, 1.1 * FRAC_PI_2);

    assert_eq!(6, mesh.vertices().len());
    let bisector = [0.0, -FRAC_1_SQRT_2, FRAC_1_SQRT_2];
    for x in [0.0, 1.0] {
        let normal = normal_at(&mesh, Reference::new(x, 0.0, 0.0));
        assert_reference(bisector, normal, "shared corner");
    }
}

#[test]
fn from_triangles_gives_normals_that_follow_the_winding() {
    let (points, triangles) = fold();
    for smooth_angle in [0.0, 1.1 * FRAC_PI_2] {
        for face in faces(&build(&triangles, &points, smooth_angle)) {
            let winding = face.winding_normal();
            for normal in face.normals {
                assert!(normal.dot(&winding) > 0.0, "{normal:?} against the winding");
            }
        }
    }
}

#[test]
fn from_triangles_skips_degenerate_triangles() {
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(2.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
    ];
    let mesh = build(&[[0, 1, 2], [0, 1, 3]], &points, 0.0);

    assert_eq!(3, mesh.vertices().len());
    assert_eq!(3, mesh.indices().len());
}

#[test]
fn an_index_past_the_points_is_an_error() {
    let (points, _) = fold();
    let result = Mesh::from_triangles(&[[0, 1, 2], [0, 1, 7]], &points, 0.0);
    assert_eq!(
        Err(BuildError::IndexOutOfRange {
            triangle: 1,
            index: 7
        }),
        result
    );
}

#[test]
fn from_triangles_gives_the_same_mesh_on_every_build() {
    // Every `HashMap` gets its own seed, so order dependence shows up here.
    let corners: Vec<WorldPoint> = (0..12)
        .map(|i| {
            let (sin, cos) = (i as f32 * TAU / 12.0).sin_cos();
            from_reference(cos, sin, 0.0)
        })
        .collect();
    let (points, triangles) = fill_loop(&corners, from_reference(0.0, 0.0, 0.5));

    let first = build(&triangles, &points, FRAC_PI_2);
    for _ in 0..16 {
        assert_eq!(first, build(&triangles, &points, FRAC_PI_2));
    }
}

// Append and join

/// The two halves of the fold, as separate meshes.
fn halves() -> (Mesh, Mesh) {
    let (points, triangles) = fold();
    let first = build(&triangles[..1], &points, 0.0);
    let second = build(&triangles[1..], &points, 0.0);
    (first, second)
}

#[test]
fn append_offsets_the_indices() {
    let (first, second) = halves();

    let mut appended = first.clone();
    appended
        .append(&Mesh::default())
        .expect("an empty mesh fits");
    appended.append(&second).expect("a small mesh fits");

    let vertices = [first.vertices(), second.vertices()].concat();
    let offset = first.vertices().len() as u32;
    let second_indices = second.indices().iter().map(|i| i + offset);
    let indices: Vec<u32> = first
        .indices()
        .iter()
        .copied()
        .chain(second_indices)
        .collect();
    assert_eq!(Ok(appended), Mesh::new(vertices, indices));
}

#[test]
fn join_gives_the_same_mesh_as_append() {
    let (first, second) = halves();

    let mut appended = first.clone();
    appended.append(&second).expect("a small mesh fits");

    assert_eq!(Ok(appended), first.join(&second));
}

#[test]
fn extend_gives_the_same_mesh_as_appending_each() {
    let (first, second) = halves();

    let mut appended = first.clone();
    appended.append(&second).expect("a small mesh fits");
    appended.append(&first).expect("a small mesh fits");

    let mut extended = first.clone();
    extended.extend(&[second, first]).expect("small meshes fit");
    assert_eq!(appended, extended);
}

// Loops

#[test]
fn fill_loop_appends_the_center_and_winds_like_the_loop() {
    let corners = [
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
        from_reference(-1.0, 0.0, 0.0),
        from_reference(0.0, -1.0, 0.0),
    ];
    let center = from_reference(0.0, 0.0, 0.0);

    let (points, triangles) = fill_loop(&corners, center);

    assert_eq!([corners.as_slice(), &[center]].concat(), points);
    assert_eq!(4, triangles.len());
    // The corners run counter-clockwise seen from `+z`, so every triangle faces
    // up, and together they cover the square of area 2.
    let mut area = 0.0;
    for face in faces(&build(&triangles, &points, 0.0)) {
        let winding = face.winding_normal();
        assert!(winding.z() > 0.0, "{winding:?} does not face up");
        area += winding.length() / 2.0;
    }
    assert_approx(2.0, area, "area");
}

#[test]
fn boundary_loops_keep_the_edge_direction() {
    // The outer loop runs counter-clockwise, the hole's clockwise.
    let (p, mesh) = ring();
    let expected = canonical(vec![
        vec![p[0], p[1], p[2], p[3]],
        vec![p[4], p[7], p[6], p[5]],
    ]);
    assert_eq!(Ok(expected), mesh.boundary_loops());
}

#[test]
fn split_vertices_are_no_boundary() {
    // Flat shading gives each triangle its own copy of the diagonal.
    let p = square(1.0);
    let mesh = build(&[[0, 1, 2], [0, 2, 3]], &p, 0.0);
    assert_eq!(6, mesh.vertices().len());

    let expected = canonical(vec![p.to_vec()]);
    assert_eq!(Ok(expected), mesh.boundary_loops());
}

#[test]
fn a_closed_mesh_has_no_boundary_loops() {
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
        from_reference(0.0, 0.0, 1.0),
    ];
    let tetrahedron = build(&[[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]], &points, 0.0);
    assert_closed("tetrahedron", &tetrahedron);

    assert_eq!(Ok(Vec::new()), tetrahedron.boundary_loops());
}

#[test]
fn touching_loops_are_split() {
    // Each loop keeps to its own triangle, however the pair is turned.
    for angle in [0.0, FRAC_PI_2, 0.75 * PI, 1.25 * PI] {
        let (p, mesh) = touching_triangles(angle);
        let expected = canonical(vec![vec![p[0], p[1], p[2]], vec![p[0], p[3], p[4]]]);
        assert_eq!(Ok(expected), mesh.boundary_loops(), "turned by {angle}");
    }
}

#[test]
fn mixed_winding_is_an_error() {
    // Both triangles run along the edge 0 -> 1.
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
        from_reference(0.0, -1.0, 0.0),
    ];
    let mesh = build(&[[0, 1, 2], [0, 1, 3]], &points, 0.0);

    let result = mesh.boundary_loops();
    assert!(
        matches!(result, Err(BuildError::Boundary { .. })),
        "{result:?}"
    );
}

// Extrude

#[test]
fn extruding_a_footprint_with_a_hole_builds_both_walls() {
    let (_, mut mesh) = ring();

    mesh.extrude(from_reference(0.0, 0.0, 0.5), 0.0)
        .expect("a valid footprint");

    assert_closed("ring", &mesh);
    assert!(((16.0 - 4.0) * 0.5 - signed_volume(&mesh)).abs() < 1e-4);
    for vertex in mesh.vertices() {
        let height = to_reference(&vertex.position).z();
        let is_bottom_or_top = height.abs() < EPS || (height - 0.5).abs() < EPS;
        assert!(is_bottom_or_top, "a vertex at the height {height}");
    }
}

#[test]
fn extruding_along_a_slanted_direction_moves_the_top() {
    let triangle = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
    ];
    let mut mesh = build(&[[0, 1, 2]], &triangle, 0.0);

    mesh.extrude(from_reference(0.5, 0.0, 1.0), 0.0)
        .expect("a valid footprint");

    assert_closed("slanted prism", &mesh);
    // A slanted prism has the volume of a straight one of the same height.
    assert_approx(0.5, signed_volume(&mesh), "volume");
    let furthest = mesh
        .vertices()
        .iter()
        .map(|v| to_reference(&v.position).x());
    assert_approx(
        1.5,
        furthest.fold(f32::NEG_INFINITY, f32::max),
        "the top's corner along x",
    );
}

#[test]
fn the_walls_of_touching_loops_share_no_vertex() {
    let (_, mut mesh) = touching_triangles(0.0);

    // Nearly every angle is smoothed, so the walls of each triangle share a
    // vertex at the origin, but the walls of the two triangles must not.
    mesh.extrude(from_reference(0.0, 0.0, 1.0), 0.99 * PI)
        .expect("a valid footprint");

    assert_closed("touching prisms", &mesh);
    assert_approx(1.0, signed_volume(&mesh), "volume");
    // The outward normals of each triangle's two walls at the origin.
    let walls = [
        [
            Reference::new(0.0, -1.0, 0.0),
            Reference::new(-1.0, 1.0, 0.0),
        ],
        [
            Reference::new(0.0, 1.0, 0.0),
            Reference::new(1.0, -1.0, 0.0),
        ],
    ];
    // Both walls weigh the same there, so a shared normal lies between theirs.
    let is_between =
        |normal: &Reference, [a, b]: &[Reference; 2]| normal.dot(a) > EPS && normal.dot(b) > EPS;
    let mut found = [0, 0];
    for vertex in mesh.vertices() {
        let normal = to_reference(&vertex.direction).normalize();
        let is_wall_at_origin =
            to_reference(&vertex.position).length() < EPS && normal.z().abs() < 0.5;
        if !is_wall_at_origin {
            continue;
        }
        let owner = walls.iter().position(|w| is_between(&normal, w));
        let owner = owner.unwrap_or_else(|| panic!("{normal:?} belongs to neither triangle"));
        found[owner] += 1;
    }
    assert_eq!([1, 1], found, "wall vertices at the origin per triangle");
}

#[test]
fn extruded_gives_the_same_mesh_as_extrude() {
    let (_, footprint) = ring();
    let direction = from_reference(0.0, 0.0, 0.5);

    let mut extruded_in_place = footprint.clone();
    extruded_in_place
        .extrude(direction, 0.0)
        .expect("a valid footprint");

    assert_eq!(Ok(extruded_in_place), footprint.extruded(direction, 0.0));
}

#[test]
fn extruding_against_the_faces_is_an_error() {
    let (_, footprint) = ring();
    let directions: [WorldVector; 3] = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(0.0, 0.0, -1.0),
        from_reference(1.0, 0.0, 0.0),
    ];
    for direction in directions {
        let mut mesh = footprint.clone();
        assert_eq!(Err(BuildError::Direction), mesh.extrude(direction, 0.0));
        assert_eq!(footprint, mesh, "a failed extrusion changed the mesh");
    }
}

#[test]
fn extruding_mixed_winding_is_an_error_and_changes_nothing() {
    let points = [
        from_reference(0.0, 0.0, 0.0),
        from_reference(1.0, 0.0, 0.0),
        from_reference(0.0, 1.0, 0.0),
        from_reference(0.25, 0.25, 0.0),
    ];
    // Both face `+z` and run along the edge 1 -> 2, so they overlap.
    let footprint = build(&[[0, 1, 2], [1, 2, 3]], &points, 0.0);

    let mut mesh = footprint.clone();
    let result = mesh.extrude(from_reference(0.0, 0.0, 1.0), 0.0);

    assert!(
        matches!(result, Err(BuildError::Boundary { .. })),
        "{result:?}"
    );
    assert_eq!(footprint, mesh, "a failed extrusion changed the mesh");
}
