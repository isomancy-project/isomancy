# Crate Charter — `core`

**Status:** Draft · **Date:** 2026-07-18 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It captures a
> crate's one job, its public surface, its dependency rules, and what's out of
> scope. It is expected to evolve as the crate is built and its consumers reveal
> what they actually need.

## Responsibility (the one job)

`core` is the **foundation layer**: the shared vocabulary every other crate
speaks. It provides three things and nothing more:

1. **ECS** — entities, components, storage, the `World`, and the notion of
   systems that operate over the world.
2. **Math** — 2D vectors, the hex coordinate system, and hex ↔ screen
   projection helpers.
3. **Time** — a clock and the timing primitives a game loop needs (delta time,
   fixed-timestep accumulator).

If a type is used by two or more other crates, it probably belongs here.

## Explicitly NOT `core`'s job

- **No rendering** — no `wgpu`, no window, no draw calls. (→ `renderer`)
- **No windowing or input** — no `winit`. (→ `input` / `game`)
- **No file or asset IO.** (→ `assets` / `persistence`)
- **No game rules** — no `Essence`, tiles, health, missions, or any specific
  game's components. `core` defines the *machinery* for components, not the
  game's components. Those live in `game`.
- **No owning the game loop** — `core` provides timing *helpers*; the loop lives
  in `game` (see architecture rule 5).

## Public API surface (sketch — will evolve)

**ECS**
- `Entity` — a lightweight id with a **generation** (so a freed id can't be
  confused with a newly reused one).
- `World` — the container. Methods roughly:
  - `spawn() -> Entity`, `despawn(Entity)`
  - `insert<T: Component>(Entity, T)`, `remove<T>(Entity)`, `get<T>/get_mut<T>`
  - `query<...>()` — iterate entities having a given set of components
- `Component` — marker/trait a type implements to be storable.
- Component storage — internal; start as `Vec<Option<T>>` indexed by entity id
  (simplest), swappable for a sparse set later without changing the API.
- Systems — plain functions taking `&mut World` (or specific queries). No
  scheduler in v1.

**Math**
- `Vec2` (f32) — basic vector ops.
- `Hex` — axial (or cube) hex coordinate + neighbor/distance helpers.
- `hex_to_screen` / `screen_to_hex` for the iso/2.5D projection.
- Possibly a `Transform` (position, maybe rotation/scale).

**Time**
- `Time` / `Clock` — total elapsed, delta time.
- Fixed-timestep accumulator helper (couples with PRD Q3).

## Dependencies

- **Internal:** none. `core` sits at layer 0 and must never depend on another
  workspace crate (architecture rule 1).
- **External (v1):** aim for near-zero. Candidates, each a deliberate choice:
  - `glam` for math — battle-tested, or hand-roll `Vec2` as a learning exercise
    (see open questions).
  - `serde` (derive) on components later, once `persistence` needs it — additive,
    no behavior change.

## In scope (v1)

- Minimal ECS sufficient to represent the demo's entities (player, tiles,
  interactable object) with composable components.
- `Vec2` + hex coordinate math + hex↔screen projection.
- Delta-time clock and a fixed-timestep accumulator.

## Out of scope (v1)

- Archetype storage, system scheduling, parallel systems, change detection,
  events/messaging — defer until a concrete need appears (per PRD Q1: build the
  *minimal* ECS, not a framework).
- Resources/singletons in the `World` — add only if a clear need shows up.
- 3D math.

## Open questions (`core`-specific)

- **C1 — `glam` vs. hand-rolled math?** Hand-rolling `Vec2`/hex is a fine Rust
  learning exercise and keeps deps at zero; `glam` is standard and saves time.
  (Leaning: hand-roll the small hex/`Vec2` surface for learning, adopt `glam`
  if the math grows.)
- **C2 — Component storage: `Vec<Option<T>>` vs. sparse set?** Start with the
  simpler `Vec<Option<T>>`; the API is designed so this can change later.
- **C3 — Does `World` hold global resources/singletons**, or only entities?
  Defer; add if needed.
- **C4 — Fixed vs. variable timestep** default (mirrors PRD Q3) — affects the
  accumulator API.
