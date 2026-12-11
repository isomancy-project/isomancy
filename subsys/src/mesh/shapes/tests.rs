//! Tests for the basic shapes, measured in reference coordinates.

use isomancy_math::{
    consts::{FRAC_PI_6, PI, SQRT_3},
    Dot,
};

use super as shapes;
use crate::mesh::tests::{
    assert_approx, assert_closed, faces, signed_volume, to_reference, Face, Reference, EPS,
};
use crate::mesh::{from_reference, BuildError, Mesh};
use isomancy_core::WorldPoint;

// The shapes with valid parameters, which must not fail.

fn sphere(radius: f32, subdivisions: u32) -> Mesh {
    shapes::sphere(radius, subdivisions).expect("a valid sphere")
}

fn cylinder(radius: f32, height: f32, segments: u32) -> Mesh {
    shapes::cylinder(radius, height, segments).expect("a valid cylinder")
}

fn regular_polygon(corners: u32, inradius: f32, first_corner: f32) -> Vec<WorldPoint> {
    shapes::regular_polygon(corners, inradius, first_corner).expect("a valid polygon")
}

fn prism(footprint: &[WorldPoint], height: f32) -> Mesh {
    shapes::prism(footprint, height).expect("a valid prism")
}

/// A shape's name, for failure messages, and how to build it.
type NamedShape = (&'static str, fn() -> Mesh);

const SHAPES: [NamedShape; 5] = [
    ("sphere", || sphere(0.5, 3)),
    ("icosahedron", || sphere(1.0, 0)),
    ("cylinder", || cylinder(0.4, 1.0, 24)),
    ("hexagonal prism", || {
        prism(&regular_polygon(6, 0.5, FRAC_PI_6), 0.25)
    }),
    ("triangular prism", || {
        prism(&regular_polygon(3, 0.3, 0.0), 2.0)
    }),
];

/// The lowest and highest reference coordinate of the vertices on `axis`.
fn extent(mesh: &Mesh, axis: usize) -> (f32, f32) {
    let coords = || {
        mesh.vertices()
            .iter()
            .map(|v| to_reference(&v.position)[axis])
    };
    let low = coords().fold(f32::INFINITY, f32::min);
    let high = coords().fold(f32::NEG_INFINITY, f32::max);
    (low, high)
}

/// The center of the mesh's bounding box.
fn center(mesh: &Mesh) -> Reference {
    let [x, y, z] = [0, 1, 2].map(|axis| {
        let (low, high) = extent(mesh, axis);
        (low + high) / 2.0
    });
    Reference::new(x, y, z)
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
        let mesh = build();
        assert_closed(name, &mesh);
        assert!(signed_volume(&mesh) > 0.0, "{name} winds inward");
    }
}

#[test]
fn shape_normals_have_unit_length_and_follow_the_winding() {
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
fn shape_normals_point_outward() {
    // Every shape is convex, so its outside is away from its center.
    for (name, build) in SHAPES {
        let mesh = build();
        let center = center(&mesh);
        for vertex in mesh.vertices() {
            let outward = to_reference(&vertex.position) - center;
            let normal = to_reference(&vertex.normal);
            assert!(
                normal.dot(&outward) > 0.0,
                "{name}: {normal:?} at {outward:?}"
            );
        }
    }
}

#[test]
fn shapes_stay_above_the_ground() {
    // The sphere's base is the bottom of the true sphere, which only a fine
    // subdivision reaches.
    for (name, build) in SHAPES {
        let (bottom, _) = extent(&build(), 2);
        assert!(bottom > -EPS, "{name} reaches down to {bottom}");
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

// Sphere

#[test]
fn sphere_vertices_are_on_the_sphere() {
    for radius in [0.5, 2.0] {
        let mesh = sphere(radius, 3);
        let center = Reference::new(0.0, 0.0, radius);
        for vertex in mesh.vertices() {
            let offset = to_reference(&vertex.position) - center;
            let normal = to_reference(&vertex.normal);
            assert_approx(radius, offset.length(), "distance to the center");
            assert_approx(radius, offset.dot(&normal), "radial normal");
        }
    }
}

#[test]
fn sphere_has_10_4n_plus_2_vertices() {
    // Each subdivision splits every face into four.
    for (subdivisions, vertices) in [(0, 12), (1, 42), (2, 162), (3, 642)] {
        let mesh = sphere(0.5, subdivisions);
        assert_eq!(
            vertices,
            mesh.vertices().len(),
            "{subdivisions} subdivisions"
        );
        assert_eq!(3 * 20 * 4_usize.pow(subdivisions), mesh.indices().len());
    }
}

#[test]
fn sphere_volume_approaches_the_true_volume() {
    // The faces cut slightly inside the true sphere.
    let ratio = signed_volume(&sphere(0.5, 3)) / (4.0 / 3.0 * PI * 0.5_f32.powi(3));
    assert!((0.98..1.0).contains(&ratio), "volume ratio {ratio}");
}

// Cylinder

#[test]
fn cylinder_spans_its_height() {
    let mesh = cylinder(0.4, 1.5, 24);
    let (bottom, top) = extent(&mesh, 2);
    assert_approx(0.0, bottom, "bottom");
    assert_approx(1.5, top, "top");

    for vertex in mesh.vertices() {
        let position = to_reference(&vertex.position);
        let radius = position.x().hypot(position.y());
        assert!(radius < 0.4 + EPS, "a vertex {radius} from the axis");
    }
    // The area of a regular 24-gon of circumradius 0.4, times the height.
    let volume = 12.0 * 0.4 * 0.4 * (PI / 12.0).sin() * 1.5;
    assert_approx(volume, signed_volume(&mesh), "volume");
}

#[test]
fn cylinder_sides_are_shaded_smooth() {
    let mesh = cylinder(0.4, 1.0, 24);
    let mut side_vertices = 0;
    for vertex in mesh.vertices() {
        let position = to_reference(&vertex.position);
        let normal = to_reference(&vertex.normal);
        if normal.z().abs() > 0.5 {
            continue;
        }
        side_vertices += 1;
        assert_approx(position.x() / 0.4, normal.x(), "side normal x");
        assert_approx(position.y() / 0.4, normal.y(), "side normal y");
        assert_approx(0.0, normal.z(), "side normal z");
    }
    // At least one vertex per segment at the bottom and one at the top.
    assert!(side_vertices >= 48, "{side_vertices} side vertices");
}

// Regular polygon

#[test]
fn regular_polygon_has_the_inradius() {
    let corners = regular_polygon(6, 0.5, FRAC_PI_6);
    assert_eq!(6, corners.len());

    let corners: Vec<Reference> = corners.iter().map(to_reference).collect();
    for (i, corner) in corners.iter().enumerate() {
        let next = corners[(i + 1) % corners.len()];
        let midpoint = (*corner + next) * 0.5;
        assert_approx(0.5, midpoint.length(), "distance to the edge");
        assert_approx(0.0, corner.z(), "height");
    }
}

#[test]
fn regular_polygon_starts_at_the_first_corner_and_turns_left() {
    let corners: Vec<Reference> = regular_polygon(6, 0.5, FRAC_PI_6)
        .iter()
        .map(to_reference)
        .collect();

    // The circumradius of a hexagon is 2/√3 times its inradius.
    let circumradius = 1.0 / SQRT_3;
    assert_approx(
        circumradius * FRAC_PI_6.cos(),
        corners[0].x(),
        "first corner x",
    );
    assert_approx(
        circumradius * FRAC_PI_6.sin(),
        corners[0].y(),
        "first corner y",
    );
    for (i, corner) in corners.iter().enumerate() {
        let next = corners[(i + 1) % corners.len()];
        assert!(corner.cross(&next).z() > 0.0, "corner {i} turns clockwise");
    }
}

// Prism

#[test]
fn prism_has_the_volume_of_its_footprint() {
    let (inradius, height) = (0.5, 0.25);
    let mesh = prism(&regular_polygon(6, inradius, FRAC_PI_6), height);

    let (bottom, top) = extent(&mesh, 2);
    assert_approx(0.0, bottom, "bottom");
    assert_approx(height, top, "top");
    // A hexagon of inradius `r` has the area `2√3·r²`.
    let volume = 2.0 * SQRT_3 * inradius * inradius * height;
    assert_approx(volume, signed_volume(&mesh), "volume");
}

// Errors

#[test]
fn invalid_parameters_are_errors() {
    let hexagon = regular_polygon(6, 0.5, 0.0);
    let line = [from_reference(0.0, 0.0, 0.0), from_reference(1.0, 0.0, 0.0)];
    let results = [
        ("a sphere of radius 0", shapes::sphere(0.0, 3)),
        ("a cylinder of radius 0", shapes::cylinder(0.0, 1.0, 24)),
        ("a cylinder of height 0", shapes::cylinder(0.4, 0.0, 24)),
        ("a cylinder of 2 segments", shapes::cylinder(0.4, 1.0, 2)),
        ("a prism of height 0", shapes::prism(&hexagon, 0.0)),
        ("a prism on 2 corners", shapes::prism(&line, 1.0)),
    ];
    for (what, result) in results {
        assert!(
            matches!(result, Err(BuildError::Parameter { .. })),
            "{what}: {result:?}"
        );
    }

    let polygons = [
        (
            "a polygon of 2 corners",
            shapes::regular_polygon(2, 0.5, 0.0),
        ),
        (
            "a polygon of inradius 0",
            shapes::regular_polygon(6, 0.0, 0.0),
        ),
        (
            "a polygon of inradius NaN",
            shapes::regular_polygon(6, f32::NAN, 0.0),
        ),
    ];
    for (what, result) in polygons {
        assert!(
            matches!(result, Err(BuildError::Parameter { .. })),
            "{what}: {result:?}"
        );
    }
}

#[test]
fn a_sphere_above_the_limit_is_an_error() {
    // 10 subdivisions would need 10·4¹⁰ + 2 = 10 485 762 vertices. The check
    // comes first, so this returns at once.
    assert_eq!(Err(BuildError::TooLarge), shapes::sphere(0.5, 10));
    assert_eq!(Err(BuildError::TooLarge), shapes::sphere(0.5, 40));
}
