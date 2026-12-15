//! Meshes on the CPU: [`Mesh`], the [`Meshes`] store, the tools that build
//! and combine meshes, and the basic [`shapes`].
//!
//! Positions and directions are in [`WorldSpace`],
//! whose axes are skewed. Describe Cartesian shapes in orthonormal reference
//! coordinates and convert them with [`from_reference`]. `render` uploads the
//! meshes to the GPU; this module has no GPU types.

mod build;
pub mod shapes;

pub use build::{fill_loop, BuildError, Triangle};
use bytemuck::{Pod, Zeroable};
use isomancy_core::{WorldPoint, WorldVector};
use isomancy_math::{Dot, Matrix, OrthSpace, Transform, Vector};
use isomancy_setup::WorldSpace;

/// A single mesh vertex: a position and a normal direction, both in the mesh's
/// own **model space** (base at `z = 0`, extending up).
///
/// Plain-old-data so it can be cast straight to bytes for a vertex buffer. Flat
/// shapes duplicate corners so each carries its face's direction; round shapes
/// share one direction between the faces that meet at a corner.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// The position relative to the mesh's origin.
    pub position: WorldPoint,
    /// The normal direction, pointing out of the surface. It need not have
    /// unit length: the shader normalizes it, so only its direction counts.
    pub direction: WorldVector,
}

impl Vertex {
    /// A vertex at `position` with the normal `direction`.
    pub const fn new(position: WorldPoint, direction: WorldVector) -> Self {
        Self {
            position,
            direction,
        }
    }
}

/// The most vertices a mesh may have.
///
/// At 24 bytes each, they fit in a GPU buffer of 192 MiB, below `wgpu`'s
/// default `max_buffer_size` of 256 MiB, so every valid mesh can be uploaded.
pub const MAX_MESH_VERTICES: usize = 1 << 23; // 24 bytes each: 192 MiB
/// The most indices a mesh may have.
///
/// At 4 bytes each, they fill a GPU buffer of 256 MiB, `wgpu`'s default
/// `max_buffer_size`, so every valid mesh can be uploaded.
pub const MAX_MESH_INDICES: usize = 1 << 26; // 4 bytes each: 256 MiB

/// A triangle mesh: [`vertices`](Mesh::vertices) and the
/// [`indices`](Mesh::indices) that join them into triangles.
///
/// A mesh is always valid: its indices form whole triangles, refer to existing
/// vertices, and stay within [`MAX_MESH_VERTICES`] and [`MAX_MESH_INDICES`].
/// Its fields are private so that nothing can break this; the vertices can
/// change through [`vertices_mut`](Mesh::vertices_mut), but not their number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// The vertices, in no particular order.
    vertices: Vec<Vertex>,
    /// Three indices into `vertices` per triangle, counter-clockwise seen
    /// from the front.
    indices: Vec<u32>,
}

impl Mesh {
    /// Checks that a mesh may have `num_vertices` vertices.
    ///
    /// Call it with the final count before building anything, so a mesh that
    /// is too large fails without allocating.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if `num_vertices` exceeds
    /// [`MAX_MESH_VERTICES`].
    pub(crate) fn check_vertices_length(num_vertices: usize) -> Result<(), BuildError> {
        (num_vertices <= MAX_MESH_VERTICES)
            .then_some(())
            .ok_or(BuildError::TooLarge)
    }

    /// Checks that a mesh may have `num_indices` indices: few enough, and a
    /// whole number of triangles.
    ///
    /// # Errors
    ///
    /// [`BuildError::TooLarge`] if `num_indices` exceeds [`MAX_MESH_INDICES`],
    /// and [`BuildError::IncompleteTriangle`] if it is not a multiple of 3.
    pub(crate) fn check_indices_length(num_indices: usize) -> Result<(), BuildError> {
        (num_indices <= MAX_MESH_INDICES)
            .then_some(())
            .ok_or(BuildError::TooLarge)?;
        num_indices
            .is_multiple_of(3)
            .then_some(())
            .ok_or(BuildError::IncompleteTriangle)
    }

    /// Checks that every index refers to one of `vertices`.
    ///
    /// # Errors
    ///
    /// [`BuildError::IndexOutOfRange`] for the first index that refers to a
    /// vertex that does not exist, with the triangle it belongs to.
    pub(crate) fn check_boundaries<T>(vertices: &[T], indices: &[u32]) -> Result<(), BuildError> {
        let v_len = vertices.len();
        let out_of_range = |&(_, &i): &(usize, &u32)| i as usize >= v_len;
        if let Some((en, &index)) = indices.iter().enumerate().find(out_of_range) {
            let triangle = en / 3;
            return Err(BuildError::IndexOutOfRange { triangle, index });
        }
        Ok(())
    }

    /// A mesh from `vertices` and `indices`, three indices per triangle,
    /// counter-clockwise seen from the front.
    ///
    /// The vertices are kept as given, directions included, so use it when
    /// the normals are already known. [`Mesh::from_triangles`] computes them
    /// instead.
    ///
    /// # Errors
    ///
    /// - [`BuildError::TooLarge`] if there are more than [`MAX_MESH_VERTICES`]
    ///   vertices or [`MAX_MESH_INDICES`] indices.
    /// - [`BuildError::IncompleteTriangle`] if the number of indices is not a
    ///   multiple of 3.
    /// - [`BuildError::IndexOutOfRange`] if an index refers to a vertex that
    ///   does not exist.
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Result<Self, BuildError> {
        Self::check_vertices_length(vertices.len())?;
        Self::check_indices_length(indices.len())?;
        Self::check_boundaries(&vertices, &indices)?;
        Ok(Self { vertices, indices })
    }

    /// The vertices.
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// The vertices, to change their positions and directions.
    ///
    /// The slice cannot grow or shrink, so the mesh stays valid. To change the
    /// triangles, replace the whole mesh. Change a stored mesh through
    /// [`Meshes::get_mut`], so that its new version is uploaded.
    pub fn vertices_mut(&mut self) -> &mut [Vertex] {
        &mut self.vertices
    }

    /// The indices, three per triangle, counter-clockwise seen from the front.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
}

/// The handle of a mesh in a [`Meshes`] store.
///
/// It is only valid for the store that gave it out. An id from another store
/// is not detected: it refers to another mesh there, or to none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u32);

/// The store of a game's meshes, each with a version.
///
/// Meshes are never removed, so a [`MeshId`] stays valid. The version starts
/// at 0 and goes up with every [`get_mut`](Meshes::get_mut), so `render` can
/// tell which meshes to upload again.
#[derive(Clone, Debug, Default)]
pub struct Meshes(Vec<(Mesh, u64)>);

impl Meshes {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `mesh` at version 0 and returns its id.
    pub fn add(&mut self, mesh: Mesh) -> MeshId {
        let id = self.0.len() as u32;
        self.0.push((mesh, 0));
        MeshId(id)
    }

    /// The mesh with `id`, or `None` if this store has none.
    pub fn get(&self, id: MeshId) -> Option<&Mesh> {
        Some(&self.0.get(id.0 as usize)?.0)
    }

    /// The mesh with `id`, to change it, or `None` if this store has none.
    ///
    /// Raises the mesh's version, whether it is changed or not, so `render`
    /// uploads it again.
    pub fn get_mut(&mut self, id: MeshId) -> Option<&mut Mesh> {
        let (mesh, version) = self.0.get_mut(id.0 as usize)?;
        *version += 1;
        Some(mesh)
    }

    /// The version of the mesh with `id`, or `None` if this store has none.
    pub fn version(&self, id: MeshId) -> Option<u64> {
        let &(_, version) = self.0.get(id.0 as usize)?;
        Some(version)
    }

    /// Every mesh with its id, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = (MeshId, &Mesh)> {
        self.0
            .iter()
            .enumerate()
            .map(|(id, (mesh, _))| (MeshId(id as u32), mesh))
    }
}

/// The world-space vector at the orthonormal reference coordinates `(x, y, z)`.
/// Use it for shapes described in Cartesian coordinates.
pub fn from_reference(x: f32, y: f32, z: f32) -> WorldVector {
    const { Transform::<OrthSpace<3>, WorldSpace, 3, 3>::new(Matrix::IDENTITY) }.dot(&Vector::<
        OrthSpace<3>,
        3,
    >::new(
        x, y, z
    ))
}

#[cfg(test)]
mod tests;
