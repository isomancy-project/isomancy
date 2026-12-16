# Charter - the `mesh` subsystem (`isomancy::subsys::mesh`)

**Status:** Draft · **Date:** 2026-12-16 · Part of
[architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Layout.** `mesh` is a module of the layer-1 crate `isomancy-subsys` (at
`subsys/`, module `subsys/src/mesh/`), re-exported by the facade as
`isomancy::subsys::mesh`; its doctests name the crate `isomancy_subsys`. As a
layer-1 subsystem it may depend on `core` and nothing else internal, and
nothing sideways (layout and rules:
[architecture.md](../architecture.md#the-workspace)). Why meshes live here and
not in `render` or `core` is recorded in the [milestone 7
design](../superpowers/specs/2026-12-09-meshes-design.md#decisions).

## Responsibility (the one job)

`mesh` holds **everything about meshes that does not need a GPU**: the meshes
themselves, the store a game keeps them in, the tools that build and combine
them, and a few basic shapes. Games build and change meshes with it, also in
tests without a GPU, and `render` draws what is in the store.

The load-bearing design line: **`mesh` never touches `wgpu`.** A `Vertex` is
plain data that casts straight to bytes, and `render` owns its buffer layout
and every upload. This mirrors the line `assets` draws for images.

Meshes are in `WorldSpace`, whose axes need not be orthogonal. Shapes are
described in orthonormal reference units and converted with `from_reference`,
so they keep their size in every basis (see the design's
[testing](../superpowers/specs/2026-12-09-meshes-design.md#testing) section).

## Explicitly NOT `mesh`'s job

- **No GPU** - no buffers, layouts or uploads. (→ `render`)
- **No game meshes** - tiles, houses and terrain belong to the game that uses
  them. The engine keeps only generic tools and basic shapes.
- **No placement** - where an entity's mesh is drawn, and how it is turned or
  scaled, comes from the entity's components, not from the mesh.

## Public API surface (sketch - will evolve)

The doc comments are the reference; this is the overview.

- `Vertex` - a position and a normal direction, which the shader normalizes.
- `Mesh` - vertices and `u32` indices, three per triangle. Its fields are
  private, so a mesh is always valid: whole triangles, indices in range, and
  within `MAX_MESH_VERTICES` and `MAX_MESH_INDICES`, which fit one GPU buffer.
  Games change vertices through `vertices_mut` (R31) and replace a mesh to
  change its triangles.
- `Meshes`, `MeshId` - the store: `add`, `get`, `get_mut` (raises the mesh's
  version, so `render` uploads it again), `version` and `iter`. Meshes are
  never removed.
- Tools (R32) - `Mesh::from_triangles` (flat or smooth normals by a
  `smooth_angle`), `append`, `extend`, `join`, `extrude`/`extruded`, and
  `fill_loop`. They return a `BuildError` instead of panicking, and leave the
  mesh unchanged when they fail.
- `shapes` - `regular_polygon`, `prism`, `cylinder` and `sphere`, all resting
  on `z = 0`.
- `from_reference` - a world vector from orthonormal reference coordinates.

## Dependencies

- **Internal:** `isomancy-core`, for `WorldPoint` and `WorldVector`.
- **External:** `isomancy-math` and `isomancy-setup` (the world space), and
  `bytemuck`, so `Vertex` casts to bytes. Pinned in
  `[workspace.dependencies]`.

## Out of scope (v1)

- **Removing meshes** from the store, and so generations in `MeshId`.
- **Textures, materials and skeletal animation** (see the design's
  [intent](../superpowers/specs/2026-12-09-meshes-design.md#intent)).
- **Collisions with meshes** - milestone 9, which may reuse these meshes.

## Open questions (`mesh`-specific)

- **MS1 - Surfaces that curve back.** `extrude` needs every triangle to face
  the extrusion direction, so a mushroom cap or more than half a sphere cannot
  be extruded. A "solidify" tool that offsets along the normals would cover
  them; add it when a game needs one.
- **MS2 - Project-defined limits.** The limits are constants today. Projects
  will set them in `isomancy-setup`
  ([setup#2](https://github.com/isomancy-project/setup/issues/2)).
