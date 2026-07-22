# Charter — `isomancy-renderer` (the layer-2 *renderer*)

**Status:** Draft · **Date:** 2026-07-22 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Crate layout.** `isomancy-renderer` (dir `render/`), **layer 2**, re-exported
by the facade as `isomancy::render`. As a layer-2 crate it may depend on `core`
and the layer-1 subsystems (`subsys`) — and on `wgpu`/`winit` — but nothing
depends on it except the facade and `sample`. Layout and dependency direction:
[architecture.md](../architecture.md#the-workspace).

## Responsibility (the one job)

`render` turns **engine state into pixels on the screen** using `wgpu`. It owns
every GPU concept in the project — the surface, device, queue, pipelines,
shaders, textures, samplers, bind groups, and the per-frame render pass — and
nothing else touches them. Given a window (from `sample`) and CPU-side pixels
(an [`Image`] from `assets`), it configures a swapchain and draws.

Its scope grows with the milestones:

- **M1 — window + init:** create a `wgpu` surface for the `sample` window,
  pick an adapter, open a device/queue, configure the swapchain, and clear the
  frame to a color each present. Proves the GPU stack is alive.
- **M2 — first sprite:** upload one `assets::Image` into a `wgpu::Texture`,
  bind it with a sampler, and draw a textured quad through a small WGSL pipeline
  with alpha blending. *(Subsumed by the tilemap draw path in M3.)*
- **M3 — hex tilemap:** read the ECS `World`, project each tile
  (`Sprite` + `IHex`) through `core::math`, and draw them **instanced** —
  painter's-sorted on the CPU (back-to-front, by grid Y then height `h`) so
  nearer/higher tiles overdraw farther ones. Viewed through a pan/zoom
  [`Camera`]. Height `h` gives the 2.5D lift.
- **M4 — input-driven movement:** draw moving **actors** on top of the tilemap.
  A `Sprite` entity is positioned by its `FHex` if it has one (an actor, used
  directly), else its `IHex` (a fixed tile) — one draw path, painter sort
  unchanged. [`Camera::look_at`] makes the view follow an actor. A per-actor
  [`Visibility`] policy drives an **X-ray cutout** so an actor is never lost
  behind terrain (see *Public API surface* below).
- **M5+ (later):** a texture atlas / real tile art, richer scenes — see *Out of
  scope* below.

The load-bearing design line, mirroring `assets`: **only `render` speaks
`wgpu`.** `core` gives it math/ECS types, `assets` gives it plain pixels; the
renderer is the single place textures and pipelines exist. This keeps
`render → {core, assets}` acyclic and keeps GPU types out of the lower layers.

## Who owns the window (resolves architecture A2)

**`sample` owns the `winit` event loop and the `Window`; `render` owns the
surface** built from it (architecture rule 5). `Renderer::new` takes an
`Arc<Window>` and calls `wgpu::Instance::create_surface` on it, yielding a
`Surface<'static>` (the `Arc` keeps the window alive for the surface's life).
The game pumps events, calls `resize` on `Resized`, and `render` on
`RedrawRequested`. The renderer never runs a loop or reads input — that stays in
`sample`/`input`.

## Public API surface (sketch — will evolve)

**`Renderer`** (implemented through M3)

- `Renderer::new(window: Arc<Window>, tile_texture: &Image) -> Result<Renderer, RendererError>`
  — synchronous (blocks on the async `wgpu` init via `pollster` internally, so
  `sample` needs no async runtime). Creates the instance/surface/adapter/device,
  configures the swapchain, uploads the shared tile texture, and builds the
  tilemap pipeline.
- `resize(&mut self, width: u32, height: u32)` — reconfigure the surface (ignores
  a zero dimension, i.e. a minimized window). The camera reads the size at draw
  time, so nothing else recomputes here.
- `render(&mut self, world: &World, camera: &Camera) -> Result<(), RendererError>`
  — project `world`'s tiles through `camera`, clear, draw the painter's-sorted
  tilemap, present. **Transient** surface errors are absorbed here
  (`Lost`/`Outdated` reconfigure and skip the frame) so `sample` never has to
  name a `wgpu` type; only an unrecoverable error surfaces.

**`Camera`** — a pan/zoom view over grid space with a **true isometric** tilt
baked in; `grid_to_clip(size)` builds the `Mat4` the shader uses. The tilt is the
`arctan(√2/2) ≈ 35.264°` camera elevation: the ground (grid Y) foreshortens by
`sin θ = 1/√3`, height rises by `cos θ = √(2/3)`. Because those differ, the matrix
maps a 3D `(x, y, h)` point (height in `z`), so height is *not* squashed with the
ground. `look_at(center)` (M4) re-centres the view on a grid-space point so the
camera can follow an actor; `pan`/`zoom_by` are unchanged. Free rotation is still
deferred (see RN1).

**`Sprite`** — the appearance **component** `sample` attaches to entities. For M3
it is a `tint` over the shared tile texture; a texture/atlas handle joins it with
R3. Position is read from the entity's own `core` coordinate (no `render` wrapper
type): an `FHex` marks a smoothly-moving **actor** (checked first, so a fractional
position wins), else an `IHex` marks a fixed **tile** (M4).

**`Visibility`** (M4) — a per-**actor** occlusion policy component. `Always` keeps
the actor readable through terrain: raised tiles (`h > 0`) drawn in front of it
and overlapping its iso-screen point (within `TILE_HALF`) have their tint alpha
multiplied by `OCCLUSION_ALPHA` (`0.35`), an **X-ray cutout**. `Occludable` (the
default when the component is absent) just lets painter order hide it; `Hidden`
skips the entity. It has no effect on plain tiles. The cutout is pure CPU-side
instance assembly — no depth buffer, pipeline, or shader change.

**`RendererError`** — one variant per fallible `wgpu` step: init
(`CreateSurface`, `RequestAdapter`, `RequestDevice`, `NoSurfaceConfig`) plus
`Surface` for an unrecoverable per-frame error. Keeping `wgpu` out of the public
error is deliberate — it preserves "only `render` speaks `wgpu`," so `sample`
handles a plain `RendererError`. Implements `std::error::Error`;
`#[non_exhaustive]`.

**Internal draw paths.** Each draw path is its own module owning its GPU
resources by value: `tilemap` (the `TilemapPipeline`) today, a sibling per new
path (e.g. entities/units) later. `Renderer` owns the shared GPU core and
composes them.

## Dependencies

- **Internal:** `isomancy-core` (math/ECS vocabulary — reads `World` for
  positions/sprites once the scene is wired) and `isomancy-subsys` (for
  `assets::Image`, the CPU pixels it uploads). Never `sample`; never the facade.
- **External (v1):** `wgpu` (GPU), `winit` (the `Window` type it builds a
  surface from), `pollster` (block on `wgpu`'s async init so the public API is
  sync), `bytemuck` (cast POD vertex/instance/uniform structs to bytes), `glam`
  (the camera's `Mat4` — the same math crate `core` re-exports its vectors from).
  All pinned in `[workspace.dependencies]`.

## In scope (v1, as milestones demand)

- Surface/device setup and a per-frame clear (M1).
- Texture upload from `assets::Image` (M2, now the shared tile texture).
- A pan/zoom `Camera` and the iso/2.5D **hex tilemap** read from the `World`,
  instanced, with painter's **depth sorting** (M3, PRD R4–R8). ✅
- Moving **actors** (`FHex`-positioned sprites) drawn over the tilemap, a
  follow `Camera::look_at`, and the `Visibility` X-ray occlusion cutout
  (M4, PRD R2/R10). ✅
- Next: a texture atlas for varied tile/actor art (R3).

## Out of scope (v1)

- **No windowing or event loop, no input.** `render` receives a `Window` and
  draws; `sample` owns the loop and feeds `input` (architecture rule 5).
- **No asset decoding or file IO** — it consumes an already-decoded `Image`;
  loading/atlases live in `assets`.
- **No game rules or ECS mutation** — it *reads* the `World` to draw; it never
  applies game logic (that is `sample`) or physics.
- **No 3D.** 2D/iso only; the `h` height axis is for 2.5D stacking, not a 3D
  pipeline.
- Text/UI, post-processing, shadows, multi-pass effects — not for the v1 demo.

## Open questions (`render`-specific)

- **RN1 — Camera type: here or in `core`? — RESOLVED (M3): here, in `render`.**
  The pan/zoom `Camera` (with the fixed **true isometric** tilt described under
  *Public API surface* above) is view state, so per rule 1 it lives in `render` —
  only `render` consumes it today. **Free rotation is deferred.** If `input`
  (tile picking) or `physics` later needs screen↔world, a minimal transform may
  move down to `core` then.
- **RN2 — Tilemap draw path & depth. — RESOLVED (M3): instanced + painter's.**
  One instanced draw (a quad per tile, per-instance grid center + tint), CPU
  painter's-sorted back-to-front by grid Y then height `h`. No depth buffer —
  that keeps alpha-blended tile edges correct. Revisit batching/atlas when tile
  count or distinct art grows (R3).
- **RN3 — Surface format & color space.** The renderer uploads the tile texture
  as `Rgba8UnormSrgb` and takes the surface's default (sRGB) format so blending
  is gamma-correct. Revisit if an HDR or non-sRGB target is ever needed.
- **RN4 — Sync vs. async init.** `new` blocks via `pollster` to keep `sample`
  free of an async runtime. If loading ever goes async (streaming assets),
  reconsider — but not for the v1 demo.

[`Image`]: ../../subsys/src/assets/image.rs
