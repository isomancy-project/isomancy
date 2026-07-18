# Engine Architecture — Crate Layout & Dependency Map

**Status:** Draft · **Date:** 2026-07-18 · Companion to [PRD.md](../PRD.md)

This document defines how the engine is split into crates and — most importantly
— **who is allowed to depend on whom.** It exists to answer the founding
question of the project: *"will splitting into subprojects become dependency
hell?"* The answer is no, **as long as the dependency direction below is
enforced.** Dependency hell comes from cycles and separately-versioned packages;
a single workspace with a strict acyclic dependency graph avoids both.

## The workspace

One Cargo workspace (monorepo). Every crate is versioned together and built with
a single `cargo build`. Engine crates are libraries; the game is the binary that
wires them together (the "composition root").

```
game-engine/                 (Cargo workspace root)
├─ Cargo.toml                (workspace members)
├─ crates/
│  ├─ core/                  ECS, math, time  — the foundation
│  ├─ assets/                asset + level-data loading
│  ├─ input/                 winit events → input state
│  ├─ physics/               dynamics + collision
│  ├─ renderer/              wgpu rendering, hex tilemap, sprites
│  └─ persistence/           save/load (serialize world state)   [added when built]
└─ game/                     the actual game (binary, composition root)
```

## Dependency map

Arrows mean **"depends on"**. The graph is a DAG — it must never contain a
cycle. Read top-to-bottom: lower layers know nothing about higher ones.

```mermaid
graph TD
    game[game &#40;binary&#41;]
    renderer[renderer]
    physics[physics]
    input[input]
    assets[assets]
    persistence[persistence]
    core[core]

    game --> renderer
    game --> physics
    game --> input
    game --> assets
    game --> persistence
    game --> core

    renderer --> core
    renderer --> assets
    physics --> core
    input --> core
    assets --> core
    persistence --> core
```

### Layered view

| Layer | Crate | May depend on (internal) | Key external deps |
|------|-------|--------------------------|-------------------|
| 0 — Foundation | `core` | *(nothing internal)* | none required (maybe `glam`; `serde` for component derives later) |
| 1 — Subsystems | `assets` | `core` | image/format loaders, `serde` |
| 1 — Subsystems | `input` | `core` | `winit` |
| 1 — Subsystems | `physics` | `core` | none |
| 1 — Subsystems | `persistence` | `core` | `serde` + a format crate |
| 2 — Rendering | `renderer` | `core`, `assets` | `wgpu`, `winit` |
| 3 — Composition root | `game` | *everything above* | `winit` (owns the event loop) |

## The golden rules (this is the whole point)

1. **`core` depends on no internal crate.** It is the shared vocabulary
   (entities, components, math, time). Everything points *toward* it.
2. **Nothing depends on `game`.** The game is a leaf. If an engine crate ever
   needs something from `game`, that thing belongs in an engine crate instead.
3. **No cycles, ever.** If crate A needs B and B needs A, the shared piece
   belongs in a lower crate (usually `core`). Rust will refuse to compile a
   cycle — treat that error as a design signal, not an obstacle to work around.
4. **Avoid sideways dependencies within a layer.** `physics` should not depend
   on `renderer`, `input` should not depend on `physics`, etc. Subsystems
   communicate through shared `core` types and are composed by `game`.
5. **The game owns the loop.** For v1 the `game` binary owns the `winit` event
   loop, creates the window, feeds raw events to `input`, hands the window to
   `renderer` for surface creation, steps `physics`, and calls `renderer`.
   `core` provides *timing helpers* (a clock / fixed-timestep accumulator), not
   the loop itself. (See open question below about extracting a reusable runner.)

## How a frame flows (v1)

```
game loop (in `game`, driven by winit):
  ├─ input:    translate this frame's winit events → InputState         (input → core)
  ├─ physics:  integrate dynamics, resolve collisions on the World      (physics → core)
  ├─ game:     apply game rules / interactions to the World             (game → core)
  └─ renderer: read World (Position, Sprite, tilemap) → draw            (renderer → core, assets)
```

Everything reads and writes the ECS `World` defined in `core`; the subsystems
never talk to each other directly.

## Build order

Crates are chartered and built **just-in-time, in dependency order** — not all
at once. Spec and build a crate only when you reach it, so each charter is
written with real knowledge from the crate below it:

1. `core` — first; everything depends on it. (See [crates/core.md](crates/core.md).)
2. `renderer` (+ minimal `assets`) — to satisfy "first sprite on screen".
3. `input`
4. `physics`
5. `persistence`
6. `game` grows alongside all of the above as the thing that consumes them.

## Open questions (architecture-level)

- **A1 — Reusable runner/app crate?** For v1 the `game` binary owns the event
  loop. A second game would then re-implement it. Decide later whether to
  extract an `app`/`runtime` crate (window + loop + wiring) so games only supply
  systems. Deferred to avoid premature abstraction.
- **A2 — Does `renderer` own the window/surface, or does `game`?** `wgpu`'s
  surface is tied to the window handle. Leaning: `game` creates the window,
  passes a handle to `renderer` for surface creation. Confirm when building the
  renderer.
- **A3 — Where does `persistence` live?** Its own crate (as drawn) vs. a module
  in `core`/`assets`. Decide when it's built (mirrors PRD Q4).
