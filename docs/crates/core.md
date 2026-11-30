# Crate Charter - `isomancy-core` (the layer-0 *core*)

**Status:** Draft · **Date:** 2026-07-18 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Crate layout.** The layer-0 "core" is a single crate, `isomancy-core` (dir
`core/`), with one module per concern: `math`, `ecs`, `time`; the facade
re-exports it as `isomancy::core` (workspace layout:
[architecture.md](../architecture.md#the-workspace)). The ergonomic `core` name
is free only as a re-exported *path segment* - a top-level crate literally named
`core` would clash with the standard library. (Inside the crate's own integration
tests it is named `isomancy_core`.) "Core" below refers to this layer.

## Responsibility (the one job)

`isomancy-core` is **layer 0**: the shared vocabulary every other crate speaks.
It provides three things and nothing more:

1. **ECS** - entities, components, storage, the `World`, and the notion of
   systems that operate over the world.
2. **Math** - 2D vectors, the hex coordinate system, and hex ↔ screen
   projection helpers.
3. **Time** - a clock and the timing primitives a game loop needs (delta time,
   fixed-timestep accumulator).

If a type is used by two or more other crates, it probably belongs here.

## Explicitly NOT `core`'s job

- **No rendering** - no `wgpu`, no window, no draw calls. (→ `render`)
- **No windowing or input** - no `winit`. (→ `input` / `sample`)
- **No file or asset IO.** (→ `assets` / `persistence`)
- **No game rules** - no `Essence`, tiles, health, missions, or any specific
  game's components. `core` defines the *machinery* for components, not the
  game's components. Those live in `sample`.
- **No owning the game loop** - `core` provides timing *helpers*; the loop lives
  in `sample` (see architecture rule 5).

## Public API surface (sketch - will evolve)

**ECS** (`core::ecs`, implemented)

- `Entity` - a lightweight id (index + **generation**), so a freed id can't be
  confused with a newly reused one; a stale handle reads as dead even after its
  index is recycled. Exposes `index()` / `generation()`.
- `World` - the container:
  - `spawn() -> Entity`, `despawn(Entity) -> bool`, `is_alive(Entity) -> bool`,
    `len()` / `is_empty()`.
  - `insert<T>(Entity, T) -> Option<T>`, `remove<T>(Entity) -> Option<T>`,
    `get<T>` / `get_mut<T>`, `contains<T>`. All no-op/`None` on a dead handle.
  - `query<T>()` / `query_mut<T>()` - iterate `(Entity, &T)` / `(Entity, &mut T)`
    over live entities that have a `T`. **Single-component in v1**; combine with
    `get` for others. Tuple/multi-component queries deferred until a system needs
    one.
- `Component` - a marker trait, **blanket-implemented** for every `'static` type,
  so game data types are storable without writing `impl Component`.
- `System` - a `type System = fn(&mut World)` alias; systems are plain functions
  (no scheduler in v1). A system needing more inputs just takes more parameters.
- Component storage - internal: one `Vec<Option<T>>` per component type behind a
  type-erased `HashMap<TypeId, Box<dyn AnyStorage>>` (C2), indexed by entity
  index; swappable for a sparse set later without changing the API.

**Math** (`core::math`, implemented)

- `Vec2` / `Vec3` (f32) - **re-exported from `glam`** (decision C1); the
  Cartesian screen/world vectors.
- `HexVec<T>` - a hex coordinate: axial `q`, `r` (the two axes **120°** apart)
  plus a vertical `h` (height) axis for stacking / 2.5D. Two concrete flavours:
  - `IHex = HexVec<i32>` - discrete tiles and logic.
  - `FHex = HexVec<f32>` - continuous positions; snap to a tile with
    `FHex::to_ihex` (cube rounding), lift with `IHex::to_fhex`.
- Ops on **both** flavours: `new`, `Add`/`Sub`/scalar `Mul`, `distance`
  (Euclidean length in the 120° metric, `√(dq²+dr²-dq·dr)`), and `to_vec2` /
  `to_vec3` projection. `IHex` adds `neighbor`/`neighbors` - the six unit steps
  of the 120° basis: `±(1,0)`, `(0,±1)`, `±(1,1)`.
- `hex_to_screen` / `screen_to_hex` (thin wrappers over `to_vec2`/`from_vec2`)
  bridge hex ↔ screen. They project the **lattice only** (hex origin → Cartesian
  origin); rotation, panning (where `(0,0)` lands) and zoom are the camera's job
  in `render`, never here - keeps layer 0 free of view state.
- Possibly a `Transform` (position, maybe rotation/scale) - not yet added.

**Time** (`core::time`, implemented)

- `Clock` - the **variable**-timestep source. `tick()` reads the wall clock and
  returns the real delta since the last tick; also tracks total `elapsed`.
  `advance(dt)` injects an exact delta for deterministic loops / tests.
  `delta`/`elapsed` (`Duration`) plus `_secs` (`f32`) convenience getters.
- `FixedTimestep` - the **fixed**-timestep accumulator (resolves C4). `from_hz`
  / `new`; `accumulate(dt)` soaks up a frame's variable time (clamped at
  `max_accumulated` to bound the "spiral of death"); `step() -> Option<Duration>`
  drains one fixed step at a time; `alpha()` gives the leftover fraction in
  `[0, 1)` for render interpolation.
- Used together (`sample` owns the loop): accumulate the `Clock` delta, drain
  `step()`s into fixed physics/logic updates, render with `alpha()`.
- `Timer` / `TimerMode` - a **poll-based** countdown (`once` / `repeating`).
  `tick(dt)` advances (drive with the fixed `dt`); read `just_finished()` /
  `finished()` / `fraction()` / `remaining()`; `reset()` re-arms. No callbacks
  and no execution - deliberately *not* an interrupt, so it stays deterministic
  and off the loop. The generic counter behind game-side timers (cooldowns,
  spawn cadence); the game's timer *components* live in `sample`, not here.

## Dependencies

- **Internal:** none. `core` sits at layer 0 and must never depend on another
  workspace crate (architecture rule 1).
- **External (v1):** aim for near-zero. Deliberate choices:
  - `glam` - **adopted** (C1) for `Vec2`/`Vec3`/vector ops in `core::math`.
  - `num-traits` - `AsPrimitive<f32>` lets one generic impl serve both `IHex`
    (`i32`) and `FHex` (`f32`) for `distance`/`to_vec2`/`to_vec3`, instead of
    duplicating those per scalar type (`i32` doesn't implement `Into<f32>`).
  - `serde` (derive) on components later, once `persistence` needs it - additive,
    no behavior change.

## In scope (v1)

- Minimal ECS sufficient to represent the demo's entities (player, tiles,
  interactable object) with composable components.
- `Vec2` + hex coordinate math + hex↔screen projection.
- Delta-time clock and a fixed-timestep accumulator.

## Out of scope (v1)

- Archetype storage, system scheduling, parallel systems, change detection,
  events/messaging - defer until a concrete need appears (per PRD Q1: build the
  *minimal* ECS, not a framework).
- Resources/singletons in the `World` - add only if a clear need shows up.
- Full 3D math / transforms. (The `h` height axis and `Vec3` projection output
  are for 2.5D stacking, not general 3D.)

## Open questions (`core`-specific)

- **C1 - `glam` vs. hand-rolled math?** **Resolved: `glam`.** `Vec2`/`Vec3` and
  vector ops come from `glam`; the hex layer (`HexVec`, projection) is hand-rolled
  on top. Hex coords are **axial `(q, r)` + height `h`**, with the `q`/`r` axes at
  **120°** (pointy-top). `num-traits::AsPrimitive` shares the `→ f32` conversion
  across `IHex`/`FHex`.
- **C2 - Component storage: `Vec<Option<T>>` vs. sparse set?** **Implemented as
  `Vec<Option<T>>`** (per-type, type-erased map). Kept behind `World`'s API, so a
  sparse set can replace it later without touching callers. Revisit if density or
  iteration cost demands it.
- **C3 - Does `World` hold global resources/singletons**, or only entities?
  Defer; add if needed.
- **C4 - Fixed vs. variable timestep ([PRD Q3](../../PRD.md#9-open-questions),
  resolved: both, "fix your timestep").** `core`'s piece:
  `Clock` is the variable source (render/UI move by the real frame delta);
  `FixedTimestep` accumulates that delta and drains fixed steps for
  physics/game-logic determinism, with `alpha()` for render interpolation. The
  loop (in `sample`) combines them; `time` stays a helper, not a loop.
