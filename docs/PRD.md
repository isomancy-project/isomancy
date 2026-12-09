# Isomancy: 2.5D isometric game engine (Rust) - product requirements document

**Status:** Approved · **Author:** Joel Hirsbrunner · **Date:** 2026-07-18 ·
**Updated:** 2026-12-01

## 1. Summary

An isometric 2.5D game engine written in Rust, built on top of the low-level
`wgpu` (GPU) and `winit` (windowing) crates, together with a first game that
runs on it: a small Minesweeper-style game with villages. The project has a dual
purpose - to **learn** how a game engine works by building one, and to end up
with a **reusable** engine for more 2.5D games later. The engine is
intentionally *not* meant to be all-powerful: each game decides what the next
version needs. Engine subsystems live in one Cargo workspace. The math library,
`isomancy-math`, is a [separate
project](https://github.com/isomancy-project/math), so it can also be used
without the engine.

## 2. Problem statement

The author wants to genuinely understand game-engine internals - rendering,
physics, ECS, input, asset handling - which is best learned by building rather
than by consuming an off-the-shelf engine. At the same time, a throwaway
one-off demo would waste that effort. The gap is: there is no engine the author
both understands top-to-bottom *and* can reuse for future 2.5D games.
Doing nothing means either staying at the "consumer of engines" level (less
learning) or repeatedly rewriting throwaway prototypes (no reuse). This project
closes that gap by producing a small, well-factored engine and a proving-ground
game in one effort.

## 3. Goals and success metrics

- **Learn to build engines and games** → The author can explain each subsystem
  and has implemented the core ones (see
  [Constraints](#7-constraints-and-dependencies)).
- **A complete v1 game** → All five levels of the [v1 game](#the-v1-game) can be
  played from start to finish, saved and resumed, using the engine.
- **Reusable for other projects** → The v1 game is its own project, created with
  `isomancy new`. A second project with a different world space builds against
  the same engine without changes to the engine's code.
- **Clean structure** → The engine builds with a single `cargo build`, and its
  crates pass their tests without the game.

## 4. Target users and use cases

- **Primary user:** The author - as both the engine's developer and its first
  consumer (writing the first game against the engine's API).
- **Possible future users:** other developers making 2.5D games. Their needs do
  not drive v1.
- **Key scenarios:**
  1. *Starting a game* - install the CLI, create a project and define its world
     space.
  2. *Adding content* - convert the project's own meshes to its world space,
     then load them with its sprites, sounds and level data.
  3. *Building a game* - use the engine for drawing, movement, collisions,
     interaction, levels, audio and saving, and keep the rules in the game.

### Long-term direction

These games guide the design, but add no v1 requirements:

1. A 2.5D platformer.
2. A tile-building game.
3. A small action RPG.
4. The final goal is a large single-player game. The player builds a world from
   tiles, and each tile is a walkable map. They guide villages until these can
   stand on their own and provide troops, and create the world's quests.
   Computer-controlled characters secretly do the same: some are allies, while
   others try to seize the player's world. The game also includes combat,
   crafting, gathering, terrain shaping, humor, and both permanent and per-run
   rewards. It all is part of a grander scheme, where a few patrons play a game
   together and see who can win the contest for control, similar to the game
   risk. The player is not introduced to this and the hidden quest is to lose
   their patron's game without him noticing being sabotaged.

## 5. Scope

### The v1 game

In a hex-grid minefield, the player uncovers tiles by walking on them, with
smooth movement and jumps. They also find a hidden village and bring
collectibles to its NPCs. There are five small levels. Minefields are generated,
while the villages and NPCs are made by hand. The game is called Stepsweeper,
and its rules are in its own
[PRD](https://github.com/isomancy-project/sample/blob/master/docs/PRD.md#6-requirements).

### In scope (v1)

- **Project setup:** a setup script, a CLI and a crate with each project's
  shared definitions (R22-R25, R38, R40-R44).
- **Rendering:** meshes supplied by the project, sprites, text and a fixed
  isometric camera (R1-R3, R19-R21, R26-R33, R39).
- **Core and math:** ECS, timing, game rules that run without a window, and
  `isomancy-math` (R4-R6, R34).
- **Gameplay:** physics, input, interaction, cutscenes and multiple levels
  (R7-R11, R35-R36).
- **Content and saving:** assets, hand-made level data, audio, and saving and
  loading (R12-R13, R17-R18, R37).

### Deferred

These are not part of v1, but v1 should not make them unnecessarily hard to add:

- Map and tile generation in the engine, blending one tile into another, and
  tile shapes other than hexagons. The v1 game generates its own minefields.
- Other camera angles, which the platformer may need.
- Skeletal animation.
- World streaming, AI factions, combat and crafting.
- Windows support for the setup script.
- `isomancy build` and `isomancy run`. For now, projects use Cargo directly.
- Publishing on crates.io, so that the CLI can be installed without cloning the
  repository. `setup.sh` is kept. See the [setup
  design](superpowers/specs/2026-12-01-setup-design.md#publishing-on-cratesio-later).

### Out of scope / non-goals (v1)

- **Networking / multiplayer** - single-player, local only.
- **Visual editor** - levels are made as data files or generated by the game.
- **Scripting layer** - game logic is written in Rust.
- **General 3D rendering** - no free camera, perspective or general 3D scene
  graph. Meshes are only drawn in the fixed isometric view.
- **Truly-from-scratch lower layers** - no raw Vulkan/OpenGL bindings or OS
  windowing.
- **Features no v1 requirement needs** - v1 is complete when the v1 game is, not
  when the engine can do everything.

## 6. Requirements

Priority: **Must** (v1 blocker) · **Should** (wanted in v1, can slip) ·
**Could** (nice-to-have / later).

### Rendering

- R1 (Must) - The system shall open a window and render textured sprites via
  `wgpu`.
- R2 (Must) - The system shall render terrain and entities so that they hide
  each other correctly for their positions in the world.
- R3 (Should) - The system shall support a texture atlas / sprite sheet so many
  sprites share GPU resources.
- R19 (Must) - The system shall render 3D meshes with directional lighting, and
  use depth testing to decide which surfaces are visible.
- R20 (Must) - The system shall provide an isometric camera with a fixed viewing
  angle that can pan and zoom.
- R21 (Must) - The engine shall convert between world and screen coordinates.
- R26 (Must) - The renderer shall not depend on a tile shape. Tile meshes,
  neighbor rules, and finding the tile at a position shall be defined outside
  it.
- R27 (Must) - An entity's `z` shall be its real height. Drawing and physics
  shall use the same value, with no hidden offset.
- R28 (Must) - The system shall display text, including numbers, dialogue and
  scores.

### Meshes

- R29 (Must) - Projects shall be able to supply their own meshes without
  changing the engine. Meshes made for one game, such as houses, shall not be
  part of the engine.
- R30 (Must) - `isomancy convert <path to mesh>` shall convert a mesh from
  orthogonal coordinates to the project's world space and save it in the
  project's resources. The originals shall be kept. Without a path, the command
  shall convert all of the project's meshes again.
- R39 (Must) - Each converted mesh shall store the basis it was converted for.
  If this differs from the basis of the project's world space, the project's
  build shall fail, and so shall loading the mesh. The error shall name the mesh
  and the command that converts it again.
- R31 (Must) - Games shall be able to read and change a mesh's vertices while
  running, and the changes shall be drawn.
- R32 (Should) - The engine shall provide tools to build meshes, such as
  extrusion, joining and calculating normals.
- R33 (Should) - The engine shall provide a few basic shapes, such as a sphere
  and prisms.

### Core

- R4 (Must) - The system shall provide an Entity–Component–System (ECS) model
  for representing game objects as entities with composable data components,
  operated on by systems. Scope for v1: a minimal ECS (generational entity ids,
  per-type component storage, systems as functions).
- R5 (Must) - The system shall run a game loop with a defined update/render
  cadence and frame timing.
- R34 (Must) - Game rules shall be able to run without a window or GPU. Actions
  such as moving and jumping shall be separate from input, so that NPCs can use
  them too.

### Math

- R6 (Must) - The engine shall use a tagged release of `isomancy-math` and make
  it available through the facade. The workspace shall build only one copy, so
  all crates share the same types. The library's features are defined in the
  [math
  PRD](https://github.com/isomancy-project/math/blob/master/docs/PRD.md#6-requirements).

### Physics

- R7 (Must) - The system shall provide smooth movement with velocity,
  acceleration and gravity. It shall support jumps and report whether an entity
  is on the ground.
- R8 (Must) - The system shall stop characters from overlapping solid objects,
  such as fences and buildings.

### Input

- R9 (Must) - The system shall map `winit` keyboard and mouse events into an
  engine-level input abstraction usable by game code.
- R10 (Must) - The player character shall be movable around the scene via input.

### Interaction

- R11 (Must) - The system shall let characters interact with objects and other
  characters, for example to collect items, talk to NPCs and deliver items.

### Cutscenes and levels

- R35 (Must) - The system shall play timed steps that can move the camera,
  objects and characters, and lock player input. Skipping a cutscene shall leave
  the game in the same state as watching it.
- R36 (Must) - Games shall be able to restart a level or switch to another one.
  Progress that carries over shall be stored separately from the current level.

### Assets, data and audio

- R12 (Must) - The system shall load sprite/atlas assets from disk.
- R13 (Must) - The system shall load hand-made level content, such as a village
  and its NPCs, from data files. Games shall be able to place it in a generated
  map.
- R37 (Must) - The system shall play sound effects and looping music.

### Persistence

- R17 (Must) - The system shall serialize the current game/world state to disk
  and restore it to an equivalent running state (save / load). The mechanism is
  generic; the set of state a game persists is defined by that game, not the
  engine.
- R18 (Should) - The persistence format shall be versioned (or version-tolerant)
  so saved state can survive changes to the data model over time.

### Project setup

- R22 (Must) - `isomancy new <project name>` shall create a project that builds
  and includes its own crate for project-wide definitions, such as the world
  space.
- R23 (Must) - The generated crate shall be called `isomancy-setup`, whatever
  the game is called. It shall not depend on the engine or the game. The engine
  and game shall use the same copy, and each project shall have its own
  definitions.
- R24 (Must) - `setup.sh` shall install the CLI and set up anything else the
  build needs, including any environment variables. It shall support Linux.
- R25 (Must) - The README shall explain the setup steps and how `isomancy-setup`
  is built before the engine.
- R38 (Must) - `isomancy --version` shall print the engine version the CLI
  belongs to. `isomancy --help` shall list the available commands and options.
- R40 (Should) - `isomancy doctor` shall check the Rust installation, and
  whether the project uses only one copy each of `isomancy-math` and
  `isomancy-setup`. It shall report if the CLI and project use different engine
  versions. Only a CLI older than the project's engine is a problem, because it
  may not know how that engine sets up a game. Once meshes can be converted, it
  shall also report outdated ones (R39).
- R41 (Should) - `isomancy new` and `isomancy init` with `--engine-path <path>`
  shall create a project that uses a local copy of the engine.
- R42 (Should) - `isomancy update [version]` shall replace the installed CLI
  with the given release, or with the newest one if no version is given. It
  shall not change any projects, so games can stay on an older engine.
- R43 (Should) - `isomancy init` shall create the same project as
  `isomancy new` in the current directory, named after that directory. It shall
  keep the files that are already there, and shall not replace a project.
- R44 (Should) - A new project shall have a README that explains how to run the
  game and how it uses its own `isomancy-setup`. `isomancy init` shall keep an
  existing README.

### Structure and quality

- R14 (Must) - The engine shall be a single Cargo workspace. Games shall depend
  on the engine, never the reverse. The math library (R6), the default
  `isomancy-setup` (R23) and the v1 game are separate projects.
- R15 (Must) - The whole workspace shall build with a single `cargo build`.
- R16 (Should) - Each engine crate shall have at least minimal unit tests and
  compile independently of any game. The test layout is defined in
  [CONVENTIONS.md](../CONVENTIONS.md#rust-specifics).

## 7. Constraints and dependencies

- **Language:** Rust.
- **External dependencies (foundational, intentional):** `wgpu` (GPU/rendering),
  `winit` (windowing/event loop). Additional small utility crates are acceptable
  where they don't defeat the learning goal (e.g. serialization for level data);
  core subsystems (rendering logic, ECS, physics, interaction) are to be
  implemented by the author rather than delegated to a full engine/ECS/physics
  crate.
- **Math library:** `isomancy-math` is developed by the author in its own
  repository. Its
  [constraints](https://github.com/isomancy-project/math/blob/master/docs/PRD.md#7-constraints-and-dependencies)
  also apply to the engine, including any future need for nightly Rust.
- **Team and timeline:** Solo project; no fixed deadline. Pace is a learning
  pace.
- **Author background:** Extensive C experience; comfortable with Rust, except
  for threads and futures, which are still being learned; more-or-less new to
  game development. This informs the risk profile below.
- **Platform:** Linux desktop. Windows support is secondary.

## 8. Assumptions and risks

### Assumptions

- `wgpu` + `winit` are the right foundation and stable enough for the project.
- Smooth movement, gravity, jumps and collisions are enough physics for v1.
- Data files are enough for hand-made villages and NPCs, without an editor.
- Game logic in Rust (no scripting layer) is acceptable for v1.

### Risks

- **Learning game development while building the engine (Likelihood: Medium ·
  Impact: Medium).** Many engine and game concepts are new to the author.
  *Mitigation:* build each feature with the part of the game that needs it, keep
  the ECS minimal (Q1), and keep the v1 game small.
- **The engine uses the wrong `isomancy-setup` (L: Low · I: High).** If a
  project's `[patch]` has the wrong URL, the engine can silently use the default
  crate. *Mitigation:* the CLI creates the `[patch]` (R22), and `doctor` checks
  it (R40).
- **Converted meshes become outdated (L: Medium · I: Low).** They no longer fit
  if the world space changes. *Mitigation:* stop the build (R39), and convert
  them all again with one command (R30).
- **Incorrect occlusion (L: Medium · I: Medium).** Objects may be drawn in front
  of or behind the wrong surfaces. *Mitigation:* test the projection and
  occlusion with small scenes.
- **Incompatible math types (L: Medium · I: High).** Cargo treats a different
  Git URL or tag as a different crate, whose types cannot be mixed.
  *Mitigation:* set the dependency once for the whole workspace (R6).
- **Over-engineering the engine boundaries too early (L: Medium · I: Medium).**
  Premature abstraction for "reusability" can stall the project. *Mitigation:*
  let the v1 game drive what the engine needs to expose, and refine APIs as
  it grows.
- **Scope creep toward "almighty engine" (L: Medium · I: Medium).**
  *Mitigation:* only add what the v1 game needs (see [Scope](#5-scope)).

## 9. Open questions

- **Q1 - ECS vs. simpler entity model for v1? - RESOLVED: ECS.** Chosen as a
  deliberate learning goal and because composition fits both Rust's ownership
  model and the intended games better than an inheritance/OOP layout.
  Constraint: build a *minimal* ECS (generational entity ids, one storage per
  component type, systems as plain functions); defer
  archetypes/scheduling/parallelism until something demands them, to avoid
  building an ECS framework instead of a game.
- **Q2 - Data format for levels *and* save state?** e.g. RON/JSON/TOML, or a
  custom format. Ideally the same serialization stack (e.g. `serde`) serves both
  level loading (R13) and persistence (R17). Decide the level format before
  milestone 9 and the save format before milestone 10. Owner: author.
- **Q3 - Fixed vs. variable timestep** for the update loop (matters for physics
  determinism). **RESOLVED: both.** Rendering uses a variable timestep, and
  physics and game logic use a fixed one. See
  [core.md](crates/core.md#public-api-surface-sketch---will-evolve).
- **Q4 - Exact initial crate list.** **RESOLVED.** The engine is named
  **Isomancy** and has an umbrella facade over layered crates. See
  [architecture.md](architecture.md#the-workspace). Whether persistence gets its
  own crate is still open (see
  [A3](architecture.md#open-questions-architecture-level)).
- **Q5 - When do textured sprites return?** **RESOLVED:** in milestone 8,
  together with text.
- **Q6 - How does the engine use each project's `isomancy-setup`?**
  **RESOLVED:** the default crate has its own repository, and each project
  replaces it with `[patch]`. See the [setup
  design](superpowers/specs/2026-12-01-setup-design.md#the-default-setup-crate).
- **Q7 - Where does the v1 game live, and what happens to `sample`?**
  **RESOLVED:** the game gets its own repository and replaces the engine's
  `sample`. See the [setup
  design](superpowers/specs/2026-12-01-setup-design.md#moving-sample-q7).
- **Q8 - Which mesh formats are used?** **RESOLVED:** originals are OBJ files,
  and converted meshes use the engine's own binary format. See the [meshes
  design](superpowers/specs/2026-12-09-meshes-design.md#decisions). How
  `isomancy convert` gets the project's basis is in the [v1
  design](superpowers/specs/2026-11-30-v1-design.md#mesh-conversion).
- **Q9 - Should text and audio use libraries?** Decide for text in milestone 8
  and for audio in milestone 11. Owner: author.
- **Q10 - Should the engine and the CLI be published on crates.io?** Then games
  could use `cargo add isomancy`. Each release would then also publish every
  engine crate, `isomancy-math` and `isomancy-setup`, and published versions
  cannot be deleted. Until then, releases are Git tags. See [what it would
  change](superpowers/specs/2026-12-01-setup-design.md#publishing-on-cratesio-later).
  Decide when v1 is complete. Owner: author.

## 10. Milestones

Milestones 1-6 are complete. Each later milestone gets its own design and plan.
The [v1 design](superpowers/specs/2026-11-30-v1-design.md#approaches) explains
the order.

1. **Workspace and window**
2. **First sprite** - replaced by 3D meshes in milestone 5.
3. **Hex tilemap** - replaced by 3D meshes in milestone 5.
4. **Input and movement**
5. **3D meshes** (R19)
6. **Setup** - `setup.sh`, the CLI with `isomancy new` and `init`, and
   `isomancy-setup` (R22-R25, R38, R40-R44). The v1 game's project is created,
   along with its PRD.
7. **Meshes** - project meshes, `isomancy convert`, and changes during play
   (R26-R27, R29-R33, R39, and the mesh check from R40).
8. **Minefield** - a playable generated level without a village, using smooth
   movement, jumps, shared actions, sprites and text. Hitting a mine restarts
   the level (R1, R3, R7, R12, R28, R34, and restarts from R36).
9. **Village** - hand-made villages, collisions, collectibles, NPCs, dialogue,
   score and the cutscene (R8, R11, R13, R35).
10. **Full game** - five levels, progress between them, saving and loading
    (R17-R18, and the rest of R36).
11. **Audio** - sound effects and looping music (R37). v1 is complete once all
    Must requirements and goals are met.
