# Charter - `isomancy-core` (the layer-0 *core*)

**Status:** Draft · **Date:** 2026-07-18 · Part of
[architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

**Crate layout.** The layer-0 "core" is a single crate, `isomancy-core` (dir
`core/`), with the modules `ecs` and `time`, plus the world-space aliases at
the root; the facade re-exports it as `isomancy::core` (workspace layout:
[architecture.md](../architecture.md#the-workspace)). The ergonomic `core` name
is free only as a re-exported *path segment* - a top-level crate literally named
`core` would clash with the standard library. (Its doctests name it
`isomancy_core`.) "Core" below refers to this layer.

## Responsibility (the one job)

`isomancy-core` is **layer 0**: the shared vocabulary every other crate speaks.
It provides three things and nothing more:

1. **ECS** - entities, components, storage, the `World`, and the notion of
   systems that operate over the world.
2. **World space** - the vector and transform aliases in the game's
   `WorldSpace`, which `subsys`, `render` and games all use.
3. **Time** - a clock and the timing primitives a game loop needs (delta time,
   fixed-timestep accumulator).

If a type is used by two or more other crates, it probably belongs here. Math
types come from
[`isomancy-math`](../architecture.md#math-is-a-separate-project) instead.

## Explicitly NOT `core`'s job

- **No rendering** - no `wgpu`, no window, no draw calls. (→ `render`)
- **No windowing or input** - no `winit`. (→ `input` / `app`)
- **No file or asset IO.** (→ `assets` / `persistence`)
- **No game rules** - no `Essence`, tiles, health, missions, or any specific
  game's components. `core` defines the *machinery* for components, not the
  game's components. Those live in the game.
- **No owning the game loop** - `core` provides timing *helpers*; the loop lives
  in `app` (see architecture rule 5).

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
  - `query<T>()` / `query_mut<T>()` - iterate `(Entity, &T)` / `(Entity, &mut
    T)` over live entities that have a `T`. **Single-component in v1**; combine
    with `get` for others. Tuple/multi-component queries deferred until a system
    needs one.
- `Component` - a marker trait, **blanket-implemented** for every `'static`
  type, so game data types are storable without writing `impl Component`.
- `#[derive(Component)]` - optional; generates the conversions between a tuple
  struct and its contents, and borrows of a single field or of those marked
  `#[as_ref]`. See the [design](../superpowers/specs/2026-12-23-component-derive-design.md).
- `System` - a `type System = fn(&mut World)` alias; systems are plain functions
  (no scheduler in v1). A system needing more inputs just takes more parameters.
- Component storage - internal: one `Vec<Option<T>>` per component type behind a
  type-erased `HashMap<TypeId, Box<dyn AnyStorage>>` (C2), indexed by entity
  index; swappable for a sparse set later without changing the API.

**World space** (at the crate root)

- `WorldPoint`, `WorldVector` - `Vector<WorldSpace, 3>`.
- `WorldToWorld` - `Transform<WorldSpace, WorldSpace, 3, 3>`, to scale or
  rotate within the world space.
- Games reach them as `isomancy::core::{WorldPoint, WorldVector,
  WorldToWorld}`.
- Spaces that belong to one crate, such as `render`'s `PixelSpace`, stay in
  that crate. See the [meshes
  design](../superpowers/specs/2026-12-09-meshes-design.md#world-vectors).

**Time** (`core::time`, implemented)

- `Clock` - the **variable**-timestep source. `tick()` reads the wall clock and
  returns the real delta since the last tick; also tracks total `elapsed`.
  `advance(dt)` injects an exact delta for deterministic loops / tests.
  `delta`/`elapsed` (`Duration`) plus `_secs` (`f32`) convenience getters.
- `FixedTimestep` - the **fixed**-timestep accumulator (resolves C4). `from_hz`
  / `new`; `accumulate(dt)` soaks up a frame's variable time (clamped at
  `max_accumulated` to bound the "spiral of death"); `step() ->
  Option<Duration>` drains one fixed step at a time; `alpha()` gives the
  leftover fraction in `[0, 1)` for render interpolation.
- Used together (`app` owns the loop): accumulate the `Clock` delta, drain
  `step()`s into fixed physics/logic updates, render with `alpha()`.
- `Timer` / `TimerMode` - a **poll-based** countdown (`once` / `repeating`).
  `tick(dt)` advances (drive with the fixed `dt`); read `just_finished()` /
  `finished()` / `fraction()` / `remaining()`; `reset()` re-arms. No callbacks
  and no execution - deliberately *not* an interrupt, so it stays deterministic
  and off the loop. The generic counter behind game-side timers (cooldowns,
  spawn cadence); the game's timer *components* live in the game, not here.

## Dependencies

- **Internal:** only `isomancy-core-derive` (at `core/derive/`), which holds
  the derive macro. See [golden rule
  1](../architecture.md#the-golden-rules-this-is-the-whole-point).
- **External:** `isomancy-math` and `isomancy-setup`, the separate projects
  for math and the `WorldSpace` (they are not workspace crates, so rule 1
  holds). `serde` (derive) for components may be added once `persistence`
  needs it.

## In scope (v1)

- Minimal ECS sufficient to represent the demo's entities (player, tiles,
  interactable object) with composable components.
- Delta-time clock and a fixed-timestep accumulator.

## Out of scope (v1)

- Archetype storage, system scheduling, parallel systems, change detection,
  events/messaging - defer until a concrete need appears (per PRD Q1: build the
  *minimal* ECS, not a framework).
- Resources/singletons in the `World` - add only if a clear need shows up.
- Math. See [architecture.md](../architecture.md#math-is-a-separate-project).

## Open questions (`core`-specific)

- **C1 - Which math library?** **Resolved:** `isomancy-math`, a
  [separate project](../architecture.md#math-is-a-separate-project), instead of
  `glam` or a module in `core`.
- **C2 - Component storage: `Vec<Option<T>>` vs. sparse set?** **Implemented as
  `Vec<Option<T>>`** (per-type, type-erased map). Kept behind `World`'s API, so
  a sparse set can replace it later without touching callers. Revisit if density
  or iteration cost demands it.
- **C3 - Does `World` hold global resources/singletons**, or only entities?
  Defer; add if needed.
- **C4 - Fixed vs. variable timestep ([PRD Q3](../PRD.md#9-open-questions),
  resolved: both, "fix your timestep").** `core`'s piece:
  `Clock` is the variable source (render/UI move by the real frame delta);
  `FixedTimestep` accumulates that delta and drains fixed steps for
  physics/game-logic determinism, with `alpha()` for render interpolation. The
  loop (in `app`) combines them; `time` stays a helper, not a loop.
