//! Tests for the mesh store, and the helpers that the tools' and shapes' tests
//! share.
//!
//! Vertices are stored in [`WorldSpace`] coordinates, so every measurement is
//! taken after converting to the orthonormal reference frame. The tests then
//! pass for every basis, and a mistake in a conversion shows up as a wrong size
//! or shape.

use std::collections::HashMap;

use isomancy_core::{WorldPoint, WorldVector};
use isomancy_math::{Dot, Matrix, OrthSpace, Transform, Vector};
use isomancy_setup::WorldSpace;

use super::{
    from_reference, BuildError, Mesh, MeshId, Meshes, Vertex, MAX_MESH_INDICES, MAX_MESH_VERTICES,
};

pub(in crate::mesh) type Reference = Vector<OrthSpace<3>, 3>;

pub(in crate::mesh) const EPS: f32 = 1e-5;

pub(in crate::mesh) fn to_reference(v: &WorldVector) -> Reference {
    Transform::<WorldSpace, OrthSpace<3>, 3, 3>::new(Matrix::IDENTITY).dot(v)
}

#[track_caller]
pub(in crate::mesh) fn assert_approx(expected: f32, actual: f32, what: &str) {
    let close = (expected - actual).abs() < EPS;
    assert!(close, "{what}: expected {expected}, got {actual}");
}

/// One triangle in the reference frame, with its vertex normals. The normals
/// are normalized here: a mesh leaves that to the GPU.
pub(in crate::mesh) struct Face {
    pub(in crate::mesh) corners: [Reference; 3],
    pub(in crate::mesh) normals: [Reference; 3],
}

impl Face {
    /// `ab × ac`: along the side the winding faces, twice the area long.
    pub(in crate::mesh) fn winding_normal(&self) -> Reference {
        let [a, b, c] = self.corners;
        (b - a).cross(&(c - a))
    }
}

pub(in crate::mesh) fn faces(mesh: &Mesh) -> Vec<Face> {
    let (triangles, rest) = mesh.indices().as_chunks::<3>();
    assert!(rest.is_empty(), "indices must form whole triangles");
    triangles
        .iter()
        .map(|t| {
            let corners = t.map(|i| mesh.vertices()[i as usize]);
            Face {
                corners: corners.map(|v| to_reference(&v.position)),
                normals: corners.map(|v| to_reference(&v.direction).normalize()),
            }
        })
        .collect()
}

/// A position rounded so that duplicated vertices compare equal.
fn weld(v: &Reference) -> [i32; 3] {
    [v.x(), v.y(), v.z()].map(|c| (c * 1e4).round() as i32)
}

/// The enclosed volume; positive only if the faces wind outward.
pub(in crate::mesh) fn signed_volume(mesh: &Mesh) -> f32 {
    let six_volumes = faces(mesh).into_iter().map(|face| {
        let [a, b, c] = face.corners;
        a.dot(&b.cross(&c))
    });
    six_volumes.sum::<f32>() / 6.0
}

/// Every edge must be used as often in one direction as in the other: an
/// unmatched edge is a hole or a neighbour with flipped winding. An edge is
/// used more than once where the walls of two touching loops meet.
#[track_caller]
pub(in crate::mesh) fn assert_closed(name: &str, mesh: &Mesh) {
    let mut edges: HashMap<([i32; 3], [i32; 3]), usize> = HashMap::new();
    for face in faces(mesh) {
        let [a, b, c] = face.corners.map(|v| weld(&v));
        for edge in [(a, b), (b, c), (c, a)] {
            *edges.entry(edge).or_default() += 1;
        }
    }
    for (&(from, to), &count) in &edges {
        let opposite = edges.get(&(to, from)).copied().unwrap_or(0);
        assert_eq!(count, opposite, "{name}: {from:?} -> {to:?} is unmatched");
    }
}

/// The three corners of the triangle at `x`.
fn corners_at(x: f32) -> Vec<Vertex> {
    let vertex = |position: WorldPoint| Vertex {
        position,
        direction: WorldVector::Z,
    };
    vec![
        vertex(WorldPoint::new(x, 0.0, 0.0)),
        vertex(WorldPoint::new(x + 1.0, 0.0, 0.0)),
        vertex(WorldPoint::new(x, 1.0, 0.0)),
    ]
}

/// A mesh with one triangle, whose first corner is at `x` on the x axis.
fn triangle_at(x: f32) -> Mesh {
    Mesh::new(corners_at(x), vec![0, 1, 2]).expect("a valid triangle")
}

/// An id that the store `meshes` has never handed out.
fn foreign_id(meshes: &Meshes) -> MeshId {
    let mut larger = Meshes::new();
    let count = meshes.iter().count();
    (0..=count)
        .map(|_| larger.add(Mesh::default()))
        .last()
        .expect("one mesh was added")
}

// The store

#[test]
fn added_meshes_get_new_ids() {
    let mut meshes = Meshes::new();
    let first = meshes.add(triangle_at(0.0));
    let second = meshes.add(triangle_at(5.0));

    assert_ne!(first, second);
    assert_eq!(Some(&triangle_at(0.0)), meshes.get(first));
    assert_eq!(Some(&triangle_at(5.0)), meshes.get(second));
}

#[test]
fn get_mut_increases_the_version() {
    let mut meshes = Meshes::new();
    let id = meshes.add(triangle_at(0.0));
    assert_eq!(Some(0), meshes.version(id));

    let _ = meshes.get(id);
    assert_eq!(Some(0), meshes.version(id), "reading is no change");

    let mesh = meshes.get_mut(id).expect("the id was just added");
    mesh.vertices_mut()[0].position = WorldPoint::new(-1.0, 0.0, 0.0);
    assert_eq!(Some(1), meshes.version(id));
    assert_eq!(
        WorldPoint::new(-1.0, 0.0, 0.0),
        meshes.get(id).unwrap().vertices()[0].position
    );
}

#[test]
fn unknown_ids_give_none() {
    let mut meshes = Meshes::new();
    meshes.add(triangle_at(0.0));
    let unknown = foreign_id(&meshes);

    assert_eq!(None, meshes.get(unknown));
    assert_eq!(None, meshes.get_mut(unknown));
    assert_eq!(None, meshes.version(unknown));
}

#[test]
fn iter_visits_the_meshes_in_order() {
    let mut meshes = Meshes::new();
    assert_eq!(0, meshes.iter().count());

    let ids = [0.0, 5.0, 10.0].map(|x| meshes.add(triangle_at(x)));
    let visited: Vec<(MeshId, &Mesh)> = meshes.iter().collect();

    let expected = [0.0, 5.0, 10.0].map(triangle_at);
    assert_eq!(3, visited.len());
    for ((id, mesh), (expected_id, expected_mesh)) in visited.iter().zip(ids.iter().zip(&expected))
    {
        assert_eq!(expected_id, id);
        assert_eq!(&expected_mesh, mesh);
    }
}

// Valid meshes

#[test]
fn new_checks_the_indices() {
    assert_eq!(Ok(Mesh::default()), Mesh::new(Vec::new(), Vec::new()));
    assert_eq!(
        Err(BuildError::IndexOutOfRange {
            triangle: 1,
            index: 3
        }),
        Mesh::new(corners_at(0.0), vec![0, 1, 2, 2, 1, 3])
    );
    assert_eq!(
        Err(BuildError::IncompleteTriangle),
        Mesh::new(corners_at(0.0), vec![0, 1, 2, 0])
    );
}

#[test]
fn vertices_mut_changes_the_vertices() {
    let mut mesh = triangle_at(0.0);
    for vertex in mesh.vertices_mut() {
        vertex.position += WorldVector::Z;
    }

    let expected: Vec<Vertex> = corners_at(0.0)
        .into_iter()
        .map(|v| Vertex {
            position: v.position + WorldVector::Z,
            ..v
        })
        .collect();
    assert_eq!(expected, mesh.vertices());
    assert_eq!([0, 1, 2], mesh.indices());
}

#[test]
fn the_limits_fit_wgpus_default_buffer_size() {
    // `wgpu::Limits::default().max_buffer_size`, which `render` requests.
    const MAX_BUFFER_SIZE: usize = 256 << 20;
    assert!(MAX_MESH_VERTICES * size_of::<Vertex>() <= MAX_BUFFER_SIZE);
    assert!(MAX_MESH_INDICES * size_of::<u32>() <= MAX_BUFFER_SIZE);
}

// Coordinates

#[test]
fn from_reference_keeps_reference_coordinates() {
    let reference = to_reference(&from_reference(1.0, -2.0, 3.0));
    assert_approx(1.0, reference.x(), "x");
    assert_approx(-2.0, reference.y(), "y");
    assert_approx(3.0, reference.z(), "z");
}
