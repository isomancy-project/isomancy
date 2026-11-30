# 2D Isometric Game Engine (Rust) - Product Requirements Document

**Status:** Draft · **Author:** Joel Hirsbrunner · **Date:** 2026-07-18

## 1. Summary

A 2D game engine written in Rust, built on top of the low-level `wgpu` (GPU) and
`winit` (windowing) crates, together with a first game that runs on it: a simple
isometric scene. The project has a dual purpose - to **learn** how a game engine
works by building one, and to end up with a **reusable** engine capable of
powering more 2D isometric games later. The engine is intentionally *not* meant
to be all-powerful; it must work well for a simple isometric game first. The
codebase is organized as a single Cargo workspace with internal crates split by
subsystem, so subsystems have clean boundaries without the versioning overhead of
separate published packages.

## 2. Problem statement

The author wants to genuinely understand game-engine internals - rendering,
physics, ECS, input, asset handling - which is best learned by building rather
than by consuming an off-the-shelf engine. At the same time, a throwaway
one-off demo would waste that effort. The gap is: there is no engine the author
both understands top-to-bottom *and* can reuse for future 2D isometric games.
Doing nothing means either staying at the "consumer of engines" level (less
learning) or repeatedly rewriting throwaway prototypes (no reuse). This project
closes that gap by producing a small, well-factored engine and a proving-ground
game in one effort.

## 3. Goals & success metrics

- **Learn engine architecture** → The author can explain and has personally
  implemented each subsystem (rendering, ECS/core, physics, input, interaction,
  assets); no subsystem is a black box.
- **A working engine** → The v1 demo (see §5) runs and is playable, driven
  entirely by the author's own engine crates on top of `wgpu`/`winit`.
- **Reusability, demonstrated in principle** → Engine crates are separated from
  the `game` crate, with the game depending on the engine (not vice versa), so a
  second game could be started as a new crate against the same engine.
- **Clean, non-tangled structure** → The project builds with a single
  `cargo build`; engine crates compile and pass their own tests independently of
  the game crate.

## 4. Target users & use cases

- **Primary user:** The author - as both the engine's developer and its first
  consumer (writing the first game against the engine's API).
- **Secondary / future user:** A developer (possibly the author later) building
  another simple 2D isometric game on top of the engine.
- **Key scenarios:**
  1. *Building the engine* - implement a subsystem in its crate, test it in
     isolation, expose a clean API.
  2. *Building a game on the engine* - the `game` crate consumes engine crates
     to assemble a playable isometric scene from hand-authored level data.
  3. *(Future)* Starting a second game as a new crate reusing the same engine.

## 5. Scope

### In scope (v1)

- **Rendering** - sprite drawing via `wgpu`; hex-grid tilemap rendering
  (isometric / 2.5D projection) with correct depth / draw-order sorting.
- **Core** - an Entity–Component–System (ECS) model, math utilities, and a game
  loop with timing (fixed/variable update).
- **Physics** - basic dynamics (velocity, acceleration, friction and/or
  gravity) plus collision detection and resolution against walls/obstacles.
- **Input** - keyboard and mouse input mapped from `winit` events into an
  engine-level input abstraction.
- **Interaction system** - the player can interact with at least one object in
  the world (e.g. collect an item, open a door).
- **Assets** - loading of sprites / texture atlases and hand-authored level data
  (data files, not a visual editor).
- **Persistence** - serialize the current game/world state to disk and restore
  it, so a session can be saved and resumed. Generic engine capability; *what* a
  given game chooses to persist is the game's concern.
- **Workspace structure** - a single Cargo workspace with internal, path-linked
  crates split by subsystem, plus a separate `game` crate. Crate layout and the
  enforced dependency direction are defined in
  [docs/architecture.md](docs/architecture.md); per-crate charters live in
  [docs/crates/](docs/crates/).

### Out of scope / non-goals (v1)

- **Networking / multiplayer** - single-player, local only.
- **Editor / visual tooling** - levels are hand-authored as data files; no GUI
  level editor for v1.
- **Audio** - deferred; isolated enough to add cleanly in a later version.
- **Scripting layer** (Lua/embedded runtime) - game logic is written in Rust for
  v1; embedding a scripting runtime is a large detour for a first Rust project.
- **3D rendering** - 2D isometric only.
- **Truly-from-scratch lower layers** - the project builds on `wgpu` and
  `winit`; writing raw Vulkan/OpenGL bindings or OS windowing is explicitly not a
  goal.
- **A large or "complete" polished game** - the v1 game is a proving-ground
  demo, not a finished title with multiple levels and win/lose polish.

## 6. Requirements

Priority: **Must** (v1 blocker) · **Should** (wanted in v1, can slip) ·
**Could** (nice-to-have / later).

### Rendering

- R1 (Must) - The system shall open a window and render sprites via `wgpu`.
- R2 (Must) - The system shall render a hex-grid tilemap in isometric / 2.5D
  projection with correct depth/draw ordering so entities occlude/are occluded
  consistently with their grid position.
- R3 (Should) - The system shall support a texture atlas / sprite sheet so many
  sprites share GPU resources.

### Core

- R4 (Must) - The system shall provide an Entity–Component–System (ECS) model
  for representing game objects as entities with composable data components,
  operated on by systems. Scope for v1: a minimal ECS (generational entity ids,
  per-type component storage, systems as functions).
- R5 (Must) - The system shall run a game loop with a defined update/render
  cadence and frame timing.
- R6 (Must) - The system shall provide 2D math utilities (vectors, and hex ↔
  screen coordinate conversion using a defined hex coordinate system, e.g.
  axial/cube).

### Physics

- R7 (Must) - The system shall integrate basic dynamics: velocity and
  acceleration, with friction and/or gravity.
- R8 (Must) - The system shall detect collisions between the player and
  walls/obstacles and resolve them so entities do not overlap solids.

### Input

- R9 (Must) - The system shall map `winit` keyboard and mouse events into an
  engine-level input abstraction usable by game code.
- R10 (Must) - The player character shall be movable around the scene via input.

### Interaction

- R11 (Must) - The system shall let the player interact with at least one world
  object (e.g. collect an item or open a door), with observable result.

### Assets & data

- R12 (Must) - The system shall load sprite/atlas assets from disk.
- R13 (Must) - The system shall load a hand-authored level (tilemap + object
  placement) from a data file.

### Persistence

- R17 (Must) - The system shall serialize the current game/world state to disk
  and restore it to an equivalent running state (save / load). The mechanism is
  generic; the set of state a game persists is defined by that game, not the
  engine.
- R18 (Should) - The persistence format shall be versioned (or version-tolerant)
  so saved state can survive changes to the data model over time.

### Structure & quality

- R14 (Must) - The project shall be a single Cargo workspace; engine subsystems
  live in separate internal crates, and a `game` crate depends on the engine
  crates (never the reverse).
- R15 (Must) - The whole workspace shall build with a single `cargo build`.
- R16 (Should) - Each engine crate shall have at least minimal unit tests and
  compile independently of the `game` crate.

## 7. Constraints & dependencies

- **Language:** Rust.
- **External dependencies (foundational, intentional):** `wgpu` (GPU/rendering),
  `winit` (windowing/event loop). Additional small utility crates are acceptable
  where they don't defeat the learning goal (e.g. math, serialization for level
  data); core subsystems (rendering logic, ECS, physics, interaction) are to be
  implemented by the author rather than delegated to a full engine/ECS/physics
  crate.
- **Team & timeline:** Solo project; no fixed deadline. Pace is a learning pace.
- **Author background:** Extensive C experience; basics of Rust; more-or-less new
  to game development. This informs the risk profile below.
- **Platform:** Desktop (whatever `wgpu`/`winit` target the author develops on);
  cross-platform is a possible side-benefit but not a v1 requirement.

## 8. Assumptions & risks

### Assumptions

- `wgpu` + `winit` are the right foundation and stable enough for the project.
- Basic dynamics + wall collision is sufficient physics for an isometric v1.
- Hand-authored data-file levels are acceptable (no editor needed) for v1.
- Game logic in Rust (no scripting layer) is acceptable for v1.

### Risks

- **Rust learning curve while learning gamedev (Likelihood: High · Impact:
  Medium).** New to Rust *and* to engines simultaneously. *Mitigation:* keep the
  ECS minimal (per Q1) rather than chasing a full framework; note that ECS's
  data-oriented layout actually cooperates with the borrow checker where an
  OOP/reference-graph design would fight it; lean on C intuition for the
  data-oriented, systems-over-arrays mindset; keep the v1 demo scope small.
- **`wgpu` / GPU-pipeline steepness (L: Medium · I: High).** Getting the first
  sprite on screen through a modern GPU API is a known cliff. *Mitigation:*
  treat "a single sprite renders" as an early explicit milestone before
  tilemaps/iso sorting.
- **Isometric depth sorting correctness (L: Medium · I: Medium).** Draw-order
  bugs are common in iso rendering. *Mitigation:* define and test the iso→screen
  and sort ordering explicitly with small scenes.
- **Over-engineering the engine boundaries too early (L: Medium · I: Medium).**
  Premature abstraction for "reusability" can stall the project. *Mitigation:*
  let the `game` crate drive what the engine needs to expose; refine APIs after
  the demo works.
- **Scope creep toward "almighty engine" (L: Medium · I: Medium).** *Mitigation:*
  the non-goals in §5 and the fixed v1 demo definition are the guardrail.

## 9. Open questions

- **Q1 - ECS vs. simpler entity model for v1? - RESOLVED: ECS.** Chosen as a
  deliberate learning goal and because composition fits both Rust's ownership
  model and the intended games better than an inheritance/OOP layout. Constraint:
  build a *minimal* ECS (generational entity ids, one storage per component type,
  systems as plain functions); defer archetypes/scheduling/parallelism until
  something demands them, to avoid building an ECS framework instead of a game.
- **Q2 - Data format for levels *and* save state?** e.g. RON/JSON/TOML, or a
  custom format. Ideally the same serialization stack (e.g. `serde`) serves both
  level loading (R13) and persistence (R17). Owner: author.
- **Q3 - Fixed vs. variable timestep** for the update loop (matters for physics
  determinism). **RESOLVED: both, "fix your timestep".** `core::time`
  ships a variable `Clock` (real frame delta, for render/UI) and a
  `FixedTimestep` accumulator that drains fixed-size steps for
  physics/game-logic (determinism), with an `alpha()` for render interpolation.
  The loop in `sample` combines them; `time` stays a helper (architecture rule 5).
- **Q4 - Exact initial crate list.** **RESOLVED (naming + umbrella).** The engine
  is **Isomancy**: an umbrella facade crate `isomancy` (the workspace root)
  re-exports the layered crates `isomancy-core` (`core/`), the `subsys/*`
  subsystems (`isomancy-{assets,input,physics,persistence}`), and
  `isomancy-renderer` (`render/`); the demo binary is `sample`. Persistence is
  its own `subsys/persistence` crate. Built just-in-time in dependency order.
  Owner: author.

## 10. Milestones (suggested phasing)

1. **Workspace + window** - Cargo workspace with the crate skeleton; a window
   opens via `winit`, `wgpu` initialized.
2. **First sprite** - a single sprite rendered on screen through the renderer
   crate. *(De-risks the biggest cliff early.)*
3. **Hex tilemap** - render a hex-grid tilemap in iso/2.5D projection with a
   defined hex coordinate system and correct depth sorting.
4. **Input + movement** - move a character around the tilemap.
5. **Physics** - basic dynamics + wall collision so movement respects solids.
6. **Interaction** - interact with one object (collect item / open door).
7. **Save/load** - serialize the demo's world state and restore it (R17).
8. **v1 demo complete** - the walkable, colliding, interactive hex scene loads
   from hand-authored data, can be saved and resumed, and runs as the
   definition-of-done deliverable.
