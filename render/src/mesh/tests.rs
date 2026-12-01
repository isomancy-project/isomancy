//! Geometry tests for the procedural meshes; no GPU needed.
//!
//! Vertices are stored in hex coordinates, so every measurement is taken after
//! converting to the orthonormal reference frame. A mistake in the hex
//! conversion then shows up as a wrong size or shape.

use std::collections::HashMap;

use isomancy_math::{
    consts::{PI, SQRT_3},
    Matrix, OrthSpace, Transform,
};

use super::*;

type Mesh = (Vec<Vertex>, Vec<u16>);
/// A shape's name, for failure messages, and its generator.
type NamedShape = (&'static str, fn() -> Mesh);
type Reference = Vector<OrthSpace<3>, 3>;

const EPS: f32 = 1e-5;

const SHAPES: [NamedShape; 6] = [
    ("hex slab", hex_slab),
    ("house", house),
    ("cylinder", cylinder),
    ("sphere", sphere),
    ("prism", prism),
    ("marker", marker),
];

/// The shapes shaded with one normal per face.
const FLAT_SHAPES: [NamedShape; 4] = [
    ("hex slab", hex_slab),
    ("house", house),
    ("prism", prism),
    ("marker", marker),
];

fn to_reference(v: &WorldVector) -> Reference {
    Transform::<WorldSpace, OrthSpace<3>, 3, 3>::new(Matrix::IDENTITY).dot(v)
}

#[track_caller]
fn assert_approx(expected: f32, actual: f32, what: &str) {
    let close = (expected - actual).abs() < EPS;
    assert!(close, "{what}: expected {expected}, got {actual}");
}

/// One triangle in the reference frame, with its vertex normals.
struct Face {
    corners: [Reference; 3],
    normals: [Reference; 3],
}

impl Face {
    /// `ab × ac`: along the side the winding faces, twice the area long.
    fn winding_normal(&self) -> Reference {
        let [a, b, c] = self.corners;
        (b - a).cross(&(c - a))
    }
}

fn faces((vertices, indices): &Mesh) -> Vec<Face> {
    let (triangles, rest) = indices.as_chunks::<3>();
    assert!(rest.is_empty(), "indices must form whole triangles");
    triangles
        .iter()
        .map(|t| {
            let corners = t.map(|i| vertices[i as usize]);
            Face {
                corners: corners.map(|v| to_reference(&v.position)),
                normals: corners.map(|v| to_reference(&v.direction)),
            }
        })
        .collect()
}

/// A position rounded so that duplicated vertices compare equal.
fn weld(v: &Reference) -> [i32; 3] {
    [v.x(), v.y(), v.z()].map(|c| (c * 1e4).round() as i32)
}

/// The enclosed volume; positive only if the faces wind outward.
fn signed_volume(mesh: &Mesh) -> f32 {
    let six_volumes = faces(mesh).into_iter().map(|face| {
        let [a, b, c] = face.corners;
        a.dot(&b.cross(&c))
    });
    six_volumes.sum::<f32>() / 6.0
}

/// Every edge must be used once in each direction: an unmatched edge is a hole
/// or a neighbour with flipped winding.
#[track_caller]
fn assert_closed(name: &str, mesh: &Mesh) {
    let mut edges: HashMap<([i32; 3], [i32; 3]), usize> = HashMap::new();
    for face in faces(mesh) {
        let [a, b, c] = face.corners.map(|v| weld(&v));
        for edge in [(a, b), (b, c), (c, a)] {
            *edges.entry(edge).or_default() += 1;
        }
    }
    for (&(from, to), &count) in &edges {
        assert_eq!(1, count, "{name}: {from:?} -> {to:?} is used repeatedly");
        let is_matched = edges.contains_key(&(to, from));
        assert!(is_matched, "{name}: {from:?} -> {to:?} has no opposite");
    }
}

#[track_caller]
fn assert_bounds(name: &str, mesh: &Mesh, min: [f32; 3], max: [f32; 3]) {
    for axis in 0..3 {
        let coords = || mesh.0.iter().map(|v| to_reference(&v.position)[axis]);
        let low = coords().fold(f32::INFINITY, f32::min);
        let high = coords().fold(f32::NEG_INFINITY, f32::max);
        assert_approx(min[axis], low, &format!("{name}, axis {axis} min"));
        assert_approx(max[axis], high, &format!("{name}, axis {axis} max"));
    }
}

// All shapes

#[test]
fn shapes_have_no_degenerate_triangles() {
    for (name, build) in SHAPES {
        let faces = faces(&build());
        assert!(!faces.is_empty(), "{name} is empty");
        let is_solid = |face: &Face| face.winding_normal().length() > 1e-6;
        assert!(faces.iter().all(is_solid), "{name}");
    }
}

#[test]
fn shapes_are_closed_and_consistently_wound() {
    for (name, build) in SHAPES {
        assert_closed(name, &build());
    }
}

#[test]
fn normals_have_unit_length_and_follow_the_winding() {
    for (name, build) in SHAPES {
        for face in faces(&build()) {
            let winding = face.winding_normal();
            for normal in face.normals {
                assert_approx(1.0, normal.length(), name);
                assert!(normal.dot(&winding) > 0.0, "{name}: {normal:?}");
            }
        }
    }
}

#[test]
fn rebuilding_a_shape_gives_the_same_mesh() {
    // Every `HashMap` gets its own seed, so order dependence shows up here.
    for (name, build) in SHAPES {
        let first = build();
        for _ in 0..16 {
            assert!(first == build(), "{name} differs between builds");
        }
    }
}

#[test]
fn flat_shapes_keep_a_separate_vertex_per_triangle_corner() {
    for (name, build) in FLAT_SHAPES {
        let (vertices, indices) = build();
        assert_eq!(indices.len(), vertices.len(), "{name}");
    }
}

#[test]
fn flat_shapes_use_the_face_normal() {
    for (name, build) in FLAT_SHAPES {
        for face in faces(&build()) {
            let expected = face.winding_normal().normalize();
            for normal in face.normals {
                assert_approx(1.0, normal.dot(&expected), name);
            }
        }
    }
}

// Sizes: a hexagon of inradius `r` has area `2√3·r²` and circumradius `2r/√3`.

#[test]
fn hex_slab_fills_a_unit_tile() {
    let mesh = hex_slab();
    let corner = 1.0 / SQRT_3;
    assert_bounds("hex slab", &mesh, [-0.5, -corner, 0.0], [0.5, corner, 1.0]);
    assert_approx(SQRT_3 / 2.0, signed_volume(&mesh), "volume");
}

#[test]
fn prism_has_its_documented_size() {
    let mesh = prism();
    let (r, h) = (0.175, 0.8);
    let corner = 2.0 * r / SQRT_3;
    assert_bounds("prism", &mesh, [-r, -corner, 0.0], [r, corner, h]);
    assert_approx(2.0 * SQRT_3 * r * r * h, signed_volume(&mesh), "volume");
}

#[test]
fn house_roof_overhangs_by_the_eave_and_stays_on_its_tile() {
    let mesh = house();
    let corner = 1.0 / SQRT_3;
    assert_bounds("house", &mesh, [-0.5, -corner, 0.0], [0.5, corner, 1.15]);

    let walls = 2.0 * SQRT_3 * 0.4 * 0.4;
    let roof = 2.0 * SQRT_3 * 0.5 * 0.5 * 0.15 / 3.0;
    assert_approx(walls + roof, signed_volume(&mesh), "volume");
}

#[test]
fn house_roof_underside_faces_down() {
    // At the height of the eaves, only the roof reaches past the wall corners.
    let wall_corner = 2.0 * 0.4 / SQRT_3;
    let is_underside = |face: &Face| {
        let is_level = face.corners.iter().all(|c| (c.z() - 1.0).abs() < EPS);
        let is_past_walls = |c: &Reference| c.x().hypot(c.y()) > wall_corner + EPS;
        is_level && face.corners.iter().any(is_past_walls)
    };
    let mut underside = faces(&house());
    underside.retain(is_underside);

    assert_eq!(6, underside.len());
    for normal in underside.iter().flat_map(|face| face.normals) {
        assert_approx(-1.0, normal.z(), "underside normal");
    }
}

#[test]
fn cylinder_is_round_with_radial_side_normals() {
    let mesh = cylinder();
    assert_bounds("cylinder", &mesh, [-0.4, -0.4, 0.0], [0.4, 0.4, 1.0]);

    // The area of a regular 24-gon of circumradius 0.4, times the height 1.
    let volume = 12.0 * 0.4 * 0.4 * (TAU / 24.0).sin();
    assert_approx(volume, signed_volume(&mesh), "volume");

    let mut side_vertices = 0;
    for vertex in &mesh.0 {
        let position = to_reference(&vertex.position);
        let normal = to_reference(&vertex.direction);
        let radius = position.x().hypot(position.y());
        if radius > EPS {
            assert_approx(0.4, radius, "radius");
        }
        if normal.z().abs() < 0.5 {
            side_vertices += 1;
            assert_approx(position.x() / 0.4, normal.x(), "side normal x");
            assert_approx(position.y() / 0.4, normal.y(), "side normal y");
        }
    }
    assert_eq!(50, side_vertices);
}

#[test]
fn sphere_is_round_and_rests_on_the_ground() {
    let mesh = sphere();
    let center = Reference::new(0.0, 0.0, 0.5);

    // An icosahedron subdivided n times has 10·4ⁿ + 2 vertices, 20·4ⁿ faces.
    assert_eq!(642, mesh.0.len());
    assert_eq!(1280 * 3, mesh.1.len());
    for vertex in &mesh.0 {
        let offset = to_reference(&vertex.position) - center;
        let normal = to_reference(&vertex.direction);
        assert_approx(0.5, offset.length(), "radius");
        assert_approx(0.5, offset.dot(&normal), "radial normal");
    }

    // The faces cut slightly inside the true sphere.
    let ratio = signed_volume(&mesh) / (4.0 / 3.0 * PI * 0.5_f32.powi(3));
    assert!((0.98..1.0).contains(&ratio), "volume ratio {ratio}");
}

#[test]
fn marker_is_a_flat_symmetric_arrow_along_x() {
    let mesh = marker();
    assert_bounds("marker", &mesh, [-0.25, -0.28, 0.0], [0.5, 0.28, 0.01]);
    // A triangle 0.75 long and 0.56 wide, 0.01 thick.
    assert_approx(0.5 * 0.75 * 0.56 * 0.01, signed_volume(&mesh), "volume");

    for vertex in &mesh.0 {
        let p = to_reference(&vertex.position);
        let expected_y = if p.x() > 0.0 { 0.0 } else { 0.28 };
        assert_approx(expected_y, p.y().abs(), "distance from the x axis");
    }
}

// Building blocks

#[test]
fn hex_corners_run_counter_clockwise_from_30_degrees() {
    for (i, corner) in hex_corners(0.5).iter().enumerate() {
        let (sin, cos) = (FRAC_PI_6 + i as f32 * FRAC_PI_3).sin_cos();
        let corner = to_reference(corner);
        assert_approx(cos / SQRT_3, corner.x(), "x");
        assert_approx(sin / SQRT_3, corner.y(), "y");
    }
}

#[test]
fn boundary_loops_keep_the_edge_direction() {
    let edges = [(5, 4), (1, 2), (3, 5), (2, 0), (4, 3), (0, 1)];
    let expected = vec![vec![0, 1, 2], vec![3, 5, 4]];
    assert_eq!(expected, boundary_loops(&edges));
}

#[test]
#[should_panic(expected = "touch at vertex 0")]
fn boundary_loops_reject_loops_that_share_a_vertex() {
    let _ = boundary_loops(&[(0, 1), (1, 2), (2, 0), (0, 3), (3, 4), (4, 0)]);
}

#[test]
fn extruding_a_footprint_with_a_hole_builds_both_walls() {
    // A 4 × 4 rhombus (corners 0-3) around a 2 × 2 hole (corners 4-7).
    let corner = |x: f32, y: f32| WorldPoint::new(x, y, 0.0);
    let square = |s: f32| [corner(-s, -s), corner(s, -s), corner(s, s), corner(-s, s)];
    let footprint = [square(2.0), square(1.0)].concat();
    let triangles: Vec<Triangle> = (0..4)
        .flat_map(|i| {
            let next = (i + 1) % 4;
            [[i, next, next + 4], [i, next + 4, i + 4]]
        })
        .collect();

    let mesh = extrusion_from_footprint(&triangles, &footprint, 0.5 * WorldVector::Z, 0.0);

    assert_closed("ring", &mesh);
    // The hex unit cell has area √3/2.
    let volume = (16.0 - 4.0) * SQRT_3 / 2.0 * 0.5;
    assert!((volume - signed_volume(&mesh)).abs() < 1e-4);
}
