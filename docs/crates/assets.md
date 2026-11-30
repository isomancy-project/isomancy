# Charter - the `assets` subsystem (`isomancy::subsys::assets`)

**Status:** Draft · **Date:** 2026-07-21 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Layout.** `assets` is a module of the layer-1 crate `isomancy-subsys` (at
`subsys/`, module `subsys/src/assets/`), re-exported by the facade as
`isomancy::subsys::assets`; its integration tests name the crate
`isomancy_subsys`. As a layer-1 subsystem it may depend on `core` and nothing
else internal, and nothing sideways (layout and rules:
[architecture.md](../architecture.md#the-workspace)).

## Responsibility (the one job)

`assets` turns **on-disk data into engine-ready values** - the loading /
decoding boundary between files and the rest of the engine. It was built
just-in-time for milestone 2 ("first sprite"), which needed one thing - decoded
sprite pixels to upload to the GPU. **The renderer no longer consumes `Image`:**
its move to flat-shaded 3D meshes (pre-physics) dropped the tile texture, so
`Image` currently has no live consumer. It stays because the loader is correct and
its next consumer is near - textured **sprites** (R1) and level loading
(R13). So today the crate still does exactly image decode and no more.

The load-bearing design line: **`assets` never touches `wgpu`.** Layer 1 hands
the renderer plain CPU-side pixels (an [`Image`]); the renderer (layer 2) owns
every GPU concept - textures, samplers, bind groups. This keeps the
`render → assets → core` direction acyclic and lets `assets` be tested with no
GPU present.

## Explicitly NOT `assets`'s job

- **No GPU** - no `wgpu`, no textures/samplers/bind groups. It produces the raw
  pixels a `wgpu::Texture` is built *from*. (→ `render`)
- **No windowing or input** - no `winit`. (→ `input` / `sample`)
- **No game rules** - it loads *data*, it does not interpret a game's meaning of
  it. Level *schemas* (what a tile or object means) live in `sample`; `assets`
  only provides the generic load + decode.
- **No save/load of live world state** - that is `persistence`'s job (writing a
  running `World` back out), a separate subsystem. `assets` is the read-side of
  authored content.

## Public API surface (sketch - will evolve)

**Images** (`assets::Image`, implemented)

- `Image` - a decoded, CPU-side RGBA8 image: row-major, top-left origin, four
  bytes per pixel (`R, G, B, A`), tightly packed, so `pixels().len() ==
  width * height * 4` - exactly the layout `wgpu` wants for a texture upload.
  - `Image::load(path) -> Result<Image, AssetError>` - read bytes, decode
    (format inferred from contents), convert to RGBA8.
  - `Image::from_rgba8(width, height, pixels) -> Result<Image, AssetError>` -
    wrap pixels already in memory, validating the length invariant.
  - `width()` / `height()` / `dimensions()` / `pixels()` / `bytes_per_row()` -
    the accessors the renderer needs to allocate and fill a texture.
- `AssetError` - `Io { path, source }` (read failed), `Decode { path, source }`
  (not a supported image), `Dimensions { .. }` (`from_rgba8` length mismatch).
  Implements `std::error::Error` (with `source`); `#[non_exhaustive]` so new
  variants (atlas, level parse) can be added without a breaking change.

## Dependencies

- **Internal:** *none yet.* Minimal image loading needs nothing from `core`.
  `isomancy-core` will be added the moment a real consumer appears - e.g. level
  loading that references entities/components, or a handle type shared with the
  renderer. Declaring the dependency before it is used would just be dead weight.
- **External (v1):** `image`, pinned in `[workspace.dependencies]` with
  **`default-features = false, features = ["png"]`** - sprites are PNG, and the
  PNG-only build stays lean. Add formats to `features` when a game needs them.
  (The architecture table sanctions "image/format loaders" as `assets`'s
  external deps.)

## In scope (v1, as consumers demand it)

- **Now:** decode sprite images from disk into `Image` (satisfies PRD R12). This
  unblocked the renderer's first sprite; with the renderer now on untextured 3D
  meshes it points forward to textured billboard actors, not the current draw
  path.
- **Next, when the renderer/tilemap asks for it:** a texture **atlas** /
  sprite-sheet source (PRD R3) - sub-rects over one `Image` - and loading a
  **hand-authored level** file (tilemap + object placement, PRD R13). The level
  data format is a still-open decision (PRD Q2) and is *not* chosen here; when
  it is, it likely rides a shared `serde` stack with `persistence`.

## Out of scope (v1)

- Any GPU upload or resource creation (renderer's job).
- An asset *manager* / cache / handle registry / hot-reload - add only when more
  than a couple of assets and a real reuse story exist; premature for one sprite.
- Shaders as assets. How fonts and sounds are loaded is decided with
  [Q9](../PRD.md#9-open-questions).
- Async / background loading - synchronous `load` is fine at this scale.

## Open questions (`assets`-specific)

- **AS1 - Level/scene data format = [PRD Q2](../PRD.md#9-open-questions)**
  (still open). RON/JSON/TOML/custom, ideally one `serde` stack shared with
  `persistence`; deferred until level loading is actually built. Nothing in the
  `Image` path depends on it.
- **AS2 - Handles vs. owned values.** For one sprite, returning an owned `Image`
  is simplest. If the renderer ends up wanting shared/cached textures, introduce
  a handle + manager then, driven by that real need (rule: let the consumer
  drive the API), not now.
- **AS3 - Where the atlas type lives** - here as `assets::Atlas` (source
  sub-rects) with the renderer holding the GPU side, most likely. Confirm when
  R3 is built.
