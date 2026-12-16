# Milestone 7 design: Meshes

**Status:** Approved · **Date:** 2026-12-09

This document covers how [milestone 7](../../PRD.md#10-milestones) will be
built. Its requirements are R26-R27, R29-R33, R39 and the mesh check from R40
in the [PRD](../../PRD.md#meshes).

## Intent

Games bring their own meshes, and the engine draws them. The engine keeps only
generic tools and basic shapes. A mesh made for one world space must never be
drawn silently in another.

**Goals:**

- A game draws a mesh from a modeling tool without changing the engine.
- `render` knows no tile shape, no game mesh and no terrain height.
- A game changes a mesh's vertices while it runs, also in tests without a GPU.
- A changed world space stops the build and names the command that fixes it.

**Not part of this milestone:** textures and materials, sprites and text
(milestone 8), collisions with meshes (milestone 9), removing meshes, and
skeletal animation. Changing large meshes on the GPU, such as characters with
thousands of vertices, belongs with skeletal animation.

**This milestone fails if** `render` still contains a hex tile, a house or a
terrain height, if an outdated mesh can be drawn, or if a project needs manual
changes before `isomancy convert` works.

## Decisions

| Question | Chosen | Rejected |
| -------- | ------ | -------- |
| Original mesh format ([Q8](../../PRD.md#9-open-questions)) | OBJ, with the engine's own parser | glTF via the `gltf` crate; RON or TOML, which would settle part of Q2 |
| Converted mesh format (Q8) | The engine's own binary format | A text format, which would also settle part of Q2 |
| Where the converter lives ([v1 design](2026-11-30-v1-design.md#mesh-conversion)) | A small crate that the CLI generates in the project's `target/` | A `convert/` crate in each project; an engine binary with `--config` |
| Where CPU meshes live | A new `subsys::mesh` module | `render`, which games cannot use without a GPU (R34); `core` |
| How an entity picks a mesh | A `MeshId` from a `Meshes` store | A `Mesh` component per entity, which loses instancing; names |
| Where conversion runs | On the CPU, one file per worker thread | On the GPU, where reading the OBJ text still dominates, and the upload and read-back cost more than the transform saves |
| Where `WorldPoint`, `WorldVector` and `WorldToWorld` live | `core`, at its root, so games use `isomancy::core::WorldPoint` | `subsys` or `render`, which other layers would reach into; `isomancy-setup`, whose items games choose |

The OBJ parser fits the learning goal and needs no new dependency. The
generated converter needs no files in the project, so existing projects can use
it without changes. The meshes stay out of `render` because a physics module in
`subsys` may need them later, and because the converter and the game's build
script would otherwise compile `wgpu`.

## World vectors

`WorldPoint`, `WorldVector` and `WorldToWorld` describe the world, so they move
from `render` to `core`, the shared vocabulary. `core` gains `isomancy-math` and
`isomancy-setup`, which are separate projects, so [rule
1](../../architecture.md#the-golden-rules-this-is-the-whole-point) still holds.
`core` re-exports all three at its root, and games reach them through the
facade's `isomancy::core`, like the rest of `core`. They stay together in one
crate. `render` stops re-exporting them with its other breaking changes.
`PixelSpace` and `PixelPoint` stay in `render`, because only the screen uses
them.

## The `mesh` module

`isomancy::subsys::mesh` holds everything about meshes that does not need a GPU.
`isomancy-subsys` gains `isomancy-math`, `isomancy-setup` and `bytemuck`. Like
the other subsystems, `mesh` uses no other subsystem.

- **`Mesh`:** vertices with a position and a normal in `WorldSpace`, and `u32`
  indices, three per triangle, counter-clockwise seen from outside. A mesh's
  origin is the point that sits on its entity's position. Its fields are
  private, so every mesh stays valid and small enough for one GPU buffer.
  Games change its vertices in place (R31), and replace it to change its
  triangles.
- **`Meshes`:** the store that games add meshes to. `add` returns a `MeshId`.
  `get_mut` counts a change, so the renderer uploads the mesh again. Meshes are
  never removed in this milestone.
- **Tools (R32):** building a mesh from triangles with flat or smooth normals,
  joining meshes, filling a loop and extruding a footprint. These are the
  private helpers in `render/src/mesh` today, made public. They change a mesh
  in place or return it, for chaining, and return an error instead of
  panicking. Loops that touch at a point are extruded as separate walls.
- **Shapes (R33):** a sphere, a cylinder and a prism with any footprint. Shapes
  are described in reference coordinates and converted to `WorldSpace` when
  they are built, so they fit every basis.
- **Files:** loading and saving converted meshes, the OBJ parser and the
  converter's entry point.

## Changes in `render`

- `Shape` becomes `Shape { mesh: MeshId, color }`. `ShapeKind` is removed.
- An optional `MeshTransform` scales, shears or mirrors a mesh per entity, so
  one uploaded mesh serves every size. Each instance carries a normal matrix,
  so normals stay perpendicular to their faces.
- `Renderer::render` also takes `&Meshes`. It uploads new meshes and meshes that
  changed since the last frame, and skips entities whose `MeshId` it does not
  know.
- **R26:** the hex slab, the house and the marker move to the sample game.
  Instancing is grouped by `MeshId`.
- **R27:** a mesh's origin is drawn at its entity's position, with no hidden
  offset. `surface_height`, the slab thickness and the `z` scale of tiles are
  removed. A game that wants a tile column builds the mesh for it.

`app`'s `Context` gains `meshes: Meshes`, and passes it to the renderer. The
template game in `cli` adds a sphere to it.

## Converted mesh files

A converted mesh is one little-endian file:

| Field | Size |
| ----- | ---- |
| Magic `ISOMESH\0` | 8 bytes |
| Format version, `1` | `u32` |
| Basis of `WorldSpace`, column by column | 9 × `f32` |
| Original path, relative to the project | `u32` length, then UTF-8 |
| Vertex count, then index count | 2 × `u32` |
| Vertices: position, then normal | 6 × `f32` each |
| Indices | `u32` each |

The basis is stored as numbers, as the [v1
design](2026-11-30-v1-design.md#technical-findings) found. Bases are compared
bit for bit, because the compiler computes both from the same constant. The
original path lets the error name the command that converts the mesh again
(R39).

## `isomancy convert [path]`

Originals are OBJ files in the project's `meshes/` folder. Converted meshes go
to `assets/meshes/`, with the same relative path and the extension `.mesh`.
Originals are never changed (R30).

1. Find the game as `doctor` does. Stop if `path` is not an `.obj` file inside
   `meshes/`.
2. Write a crate to `target/isomancy/convert/`. It has an empty `[workspace]`, a
   dependency on `isomancy-subsys` from the same source as the game's engine,
   and the game's `[patch]` for `isomancy-setup`. It starts with a copy of the
   game's `Cargo.lock`, so it uses the same versions. Its `main` only calls the
   engine's converter.
3. Run it with `cargo run`. It converts `path`, or every OBJ file in `meshes/`,
   and prints each mesh it wrote.

**Threads:** each file is converted by one thread. Several files go into a
queue that worker threads take from, one worker per available CPU core, but no
more than there are files. The queue uses only the standard library. A file
that fails does not stop the others: every error is printed, and the output
lists the results in path order, whichever thread finished first.

**OBJ:** `v`, `vn` and `f` are read. Faces may use the forms `v`, `v/vt`,
`v//vn` and `v/vt/vn`, negative indices, and more than three corners, which are
split into a fan. Everything else is ignored. Without normals, faces are shaded
flat. OBJ files are right-handed with `+z` up and one unit per reference unit.
In Blender, this means exporting with *Up: Z* and *Forward: Y*.

Positions and normals are converted in the same way as the engine's shapes, so
converted meshes and shapes are shaded alike.

## The mesh check (R39, R40)

- **Loading:** `Mesh::load` fails if the file's basis differs from
  `WorldSpace::BASIS`. The error names the mesh and says
  `run 'isomancy convert meshes/<name>.obj'`.
- **Building:** `isomancy new` and `init` add a `build.rs` that checks every
  file in `assets/meshes/` with the same function, and fails with the same
  message. Its build dependency `isomancy-subsys` has the same source as the
  engine, and `[patch]` gives it the project's `isomancy-setup`. Existing
  projects, such as `sample`, add the file by hand.
- **`doctor`:** runs the generated converter in check mode, and lists outdated
  meshes. If the converter cannot be built, the check fails and says why.

## Testing

- **`mesh`:** unit tests cover the tools and shapes moved from `render`, the
  version count of `Meshes`, the file format, including damaged files and an
  outdated basis, and the OBJ forms above. The queue returns results in order,
  uses more than one thread, and keeps going after a failed file.
- **Any basis:** the shape tests also pass with an orthogonal and a doubled hex
  basis, using a patched `isomancy-setup`. This is the check that [milestone
  6](2026-12-01-setup-design.md#technical-findings) left open. Result on
  2026-12-16: all 48 `mesh` tests pass with `Matrix::IDENTITY` and with twice
  `HexSpace3D::BASIS`. The shapes needed lengths in reference units for this:
  the default basis hid the bug, because its height axis has unit length.
- **`render`:** the GPU tests draw meshes from a `Meshes` store, including one
  that changes between two frames.
- **CLI:** unit tests cover the generated crate and the path checks. Ignored
  tests convert a mesh in a new project, and check that an outdated mesh stops
  the build and is reported by `doctor`.

## Order of work

1. The world vectors move to `core`.
2. The `mesh` module, with the tools and shapes.
3. `render` and `app` use `Meshes`, and the game meshes and height offset leave
   `render`.
4. The file format and the OBJ converter.
5. `isomancy convert`, the build check and `doctor`.
6. `sample` uses the new interface and brings its own meshes.

## Left to the builder

- How the code is split into modules and functions.
- The exact messages.
