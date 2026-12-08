# Milestone 6 design: Setup

**Status:** Approved · **Date:** 2026-12-01

This document covers how [milestone 6](../../PRD.md#10-milestones) will be
built. Its requirements are R22-R25, R38 and R40-R42 in the
[PRD](../../PRD.md#project-setup).

## Intent

A new game should start with one command, use its own world space, and share the
engine with other games. Creating the v1 game this way tests the setup before
the game depends on it.

**Goals:**

- A new project builds, opens a window and draws a shape.
- The engine and game always use the same `isomancy-setup`.
- Games do not copy the window and game loop code.

**Not part of this milestone:**

- `isomancy convert`, the mesh check, and checking for outdated meshes with
  `doctor` (milestone 7).
- A fixed timestep for game rules (milestone 8).
- Updating existing projects, `isomancy build`, `isomancy run`, publishing on
  crates.io, and Windows.

**This milestone fails if** a new project needs manual changes before it builds,
if it silently uses the default `isomancy-setup`, or if `app` gains features
that no game uses yet.

## Approaches

### Where the default `isomancy-setup` lives (Q6)

| Approach | Benefit | Drawback |
| -------- | ------- | -------- |
| **Its own repository, replaced with `[patch]` (chosen)** | Works with Git and local engines | One more repository to maintain |
| The engine's repository, replaced with `[patch]` | No extra repository | Failed with a local engine, which R41 needs |
| A copy of the engine in each game | No `[patch]` | Games do not share one engine |

### How a new project gets its `isomancy-setup`

| Approach | Benefit | Drawback |
| -------- | ------- | -------- |
| **Copy the version the engine uses (chosen)** | No second copy of the files, and it always matches the engine | The first run may need internet access |
| Templates in the CLI | Works offline | The files exist twice, and can become different |

### Who owns the window and game loop (A1)

| Approach | Benefit | Drawback |
| -------- | ------- | -------- |
| **An `app` crate in the engine (chosen)** | Short template, and games get fixes by updating the engine | Its interface must be designed now |
| A loop in each game | Full control for each game | Each game has its own copy to fix |

## The default setup crate

The [`setup` repository](https://github.com/isomancy-project/setup) contains the
default `isomancy-setup`. The engine uses it when it is built by itself, and new
projects start with a copy of it.

- The engine's root [Cargo.toml](../../../Cargo.toml) sets its URL and tag once,
  without a `version`. The game's copy can therefore have any version.
- The engine, the default crate and each game's copy must use the same
  `isomancy-math` URL and tag. To update math, release a new `setup` tag first.
  Then update both tags in the engine together. Existing games must change the
  math tag in their copy when they update the engine.
- Every item the engine needs from `isomancy-setup` must also be added to
  existing games. Only add an item if the engine needs it and games need to
  choose its value.
- Published tags never move.

## The `app` crate

`isomancy-app` is in `app/` and is available as `isomancy::app`. It is layer 3,
and depends on `core`, `subsys`, `render` and `winit`. Games move to layer 4. No
engine crate depends on `app`, except the facade.

It takes over what the engine's `sample` does today: creating the window and
renderer, passing on input and size changes, measuring time, and drawing each
frame. Its interface looks like this, though details may change:

```rust
/// The engine state a game can read and change.
pub struct Context {
    pub world: World,
    pub camera: Camera,
    pub input: InputState,
}

pub trait Game: Sized {
    /// Create the game and its first entities.
    fn new(context: &mut Context) -> Self;

    /// Advance the game by `dt` seconds.
    fn update(&mut self, context: &mut Context, dt: f32);
}

/// Open a window and run the game until the window is closed.
pub fn run<G: Game>(title: &str) -> Result<(), AppError>;
```

- **Frame order:** measure the time, call `update`, draw the `World`, and then
  call `InputState::end_frame`. Games do not need a drawing function, because
  the renderer draws the `World`.
- **Size changes:** both the renderer and the camera get the new size.
- **Scrolling:** `app` converts the mouse wheel and touchpad to one unit, as
  `sample` does today.
- **Errors:** `run` returns errors from the event loop, window and renderer.
  Today, `sample` only prints most of them and still exits successfully.
- **Without a window:** `Context` can be created without a window or GPU, so
  tests can call `new` and `update` directly. This prepares for R34.

`winit` and `wgpu` are not part of this interface. Keys use `input::Key`, so
games do not need either dependency.

## The CLI

The package in `cli/` is renamed from `engine-cli` to `isomancy-cli`, and its
command stays `isomancy`. Its `[[bin]]` sets `doc = false`, because its docs
would otherwise overwrite those of the `isomancy` library. All engine crates and
the CLI share one version and `rust-version`, set in `[workspace.package]`. The
minimum Rust version is the same as for `isomancy-math`.

Every error says what went wrong and how to fix it, and makes the command exit
with a status other than 0.

### `isomancy new <name> [--engine-path <path>]`

1. Stop if:
   - the name is not one directory name (it is empty, `.` or `..`, or contains
     `/`);
   - the target directory already exists;
   - the name is `isomancy` or starts with `isomancy-`;
   - the current directory is inside a Cargo package or workspace, because
     `cargo init` could add the game to that workspace;
   - the engine path does not contain the `isomancy` package.
2. Create the directory with `fs::create_dir`, which fails if it already
   exists, and then run `cargo init --name=<name>` in it. Cargo checks the name,
   and creates a Git repository if the project is not already in one. The CLI
   creates the directory itself, so that it only ever deletes a directory that
   it created, even if one appears while the engine is being checked.
3. Replace `Cargo.toml` and `src/main.rs`, and write `README.md`, using the
   templates. At this point, `Cargo.toml` has an empty `[workspace]` and the
   engine dependency, but no `members` or `[patch]`.
4. Run `cargo metadata --format-version 1` in the project. There must be exactly
   one `isomancy-setup`, and it must come from Git. Its `manifest_path` shows
   where its files are, and its `source` contains the URL for `[patch]`. The CLI
   therefore does not store the URL or tag of the `setup` repository.
5. Copy `src/`, `Cargo.toml`, `clippy.toml`, `LICENSE-MIT` and `LICENSE-APACHE`
   to `setup/` in the project. Do not copy anything else, especially `.git`.
6. Add `members = ["setup"]` and the `[patch]` section to `Cargo.toml`. A
   comment above `[patch]` says that it makes the engine use the game's copy.
7. Run `cargo metadata` again. Check that the only `isomancy-setup` is the one
   in the project. This also updates `Cargo.lock`.
8. Print the next steps: enter the directory and use `cargo run`.

If a step fails after the directory was created, the CLI deletes that directory.
It never deletes a directory that already existed.

**Engine source:**

- **By default**, the project uses the engine's Git URL and the tag `v<CLI
  version>`. If this tag has not been published, the command fails and suggests
  `--engine-path`. After each release, raise the version before changing the
  engine or templates, so an unreleased CLI never uses an older engine.
- **With `--engine-path`**, the path is relative to the current directory. In
  `Cargo.toml`, it is stored relative to the new project. The project and engine
  can then be moved together.

**Templates:** there are three, in `cli/src/templates/`: `Cargo.toml.template`,
`src/main.rs.template` and `README.md.template`. `lib.rs.template` is removed.
The README says how to run the game and check it with `isomancy doctor`, and
explains `setup/` and `[patch]`. It links to the engine's README for installing
Rust and the CLI. The template for `main.rs` opens a window with one sphere:

```rust
//! The game's entry point.

use isomancy::app::{run, AppError, Context, Game};
use isomancy::math::ConstZero;
use isomancy::render::{Shape, ShapeKind, WorldPoint};

struct MyGame;

impl Game for MyGame {
    fn new(context: &mut Context) -> Self {
        let entity = context.world.spawn();
        context.world.insert(entity, WorldPoint::ZERO);
        let shape = Shape::new(ShapeKind::Sphere, [0.6, 0.3, 0.8, 1.0]);
        context.world.insert(entity, shape);
        Self
    }

    fn update(&mut self, _context: &mut Context, _dt: f32) {}
}

fn main() -> Result<(), AppError> {
    run::<MyGame>("{{PROJECT_NAME}}")
}
```

### `isomancy init [--engine-path <path>]`

Creates the same project as `isomancy new`, but in the current directory, like
`cargo init`. This suits a repository that was created on GitHub and cloned.
The differences are:

- The game is named after the directory, which must pass the same name checks.
- It stops if the directory already has `Cargo.toml`, `Cargo.lock`, `src/` or
  `setup/`. Other files, such as `.git` and `LICENSE`, stay.
- It keeps an existing `README.md` instead of writing its own.
- The engine path is relative to the current directory, which is also the
  project.
- If a step fails, it deletes only what it created: the files and directories
  above that did not exist before, `.gitignore` and `.git`. It writes back an
  existing `.gitignore`, which `cargo init` changes. It never deletes the
  directory itself, and treats a symlink as an existing file, so it neither
  writes through nor deletes one.

### `isomancy doctor`

Each check prints whether it passed, and how to fix it if it did not. The
command exits with status 1 if a check fails.

| Check | Result if not met |
| ----- | ----------------- |
| `cargo` can read the project, `rustc` works, and `rustc` has at least the engine's `rust-version` | Failure |
| The CLI is at least the project's engine version | Failure if the CLI is older, because it may not know how that engine sets up a game. A newer CLI only reports both versions: a game may stay on an older engine, for example after a breaking change |
| There is only one `isomancy-math` | Failure |
| There is only one `isomancy-setup`, and it is the one in the project | Failure |

The last check also finds a `[patch]` with the wrong URL. Cargo can still build
the project in that case, but the engine would use the default world space.

All checks need a game: a project that depends on the engine and is not the
engine itself. In any other directory, the command fails and says how to create
a game.

### `isomancy update [version]`

This replaces the installed CLI using `cargo install --locked --git <engine URL>
--tag <tag> isomancy-cli`. It never changes a project. To use another engine
version, a game changes the tag in its own `Cargo.toml`. A game that uses a
local engine gets its changes from that copy.

- **With a version:** install the tag `v<version>`, even if it is older. `0.2.0`
  and `v0.2.0` mean the same.
- **Without a version:** find the newest `vX.Y.Z` tag with `git ls-remote`.
  Other tags, such as `Milestone-4`, are ignored. Versions are compared as
  numbers, so `v0.10.0` is newer than `v0.9.0`. If the installed CLI is the same
  version or newer, say so and change nothing.
- **If it fails**, the installed CLI does not change. If the tag does not exist,
  say so before running `cargo install`, because Cargo reports this as a network
  error and tries again several times.

### `--version` and `--help`

Both come from clap, so `Commands` has no entries for them. An entry for `Help`
conflicts with clap's own `help` command and makes the CLI panic in debug
builds.

- `--version` prints the CLI's version, which is also the engine's version.
- `--help` lists the commands and options. It does not repeat the README's
  setup steps: anyone who can run `isomancy` has already done them.

## `setup.sh` and the README

`setup.sh` is in the engine's `scripts/` directory, and can be run from any
directory. It:

1. checks that `cargo` is available, and links to <https://rustup.rs> if not. It
   does not install Rust itself;
2. runs `cargo install --path cli --locked`. If another package, such as the old
   `engine-cli`, already installed `isomancy`, it prints how to uninstall that
   package. It does not use `--force`;
3. checks that the `isomancy` command can be found. If not, it prints how to add
   Cargo's `bin` directory to `PATH`. It does not change any shell files.

The build needs no environment variables.

The README's "Setup" section explains how to run `setup.sh` and create a
project. It also explains that Cargo builds `isomancy-setup` before the engine,
and how `[patch]` selects the project's copy (R25).

## Moving `sample` (Q7)

The v1 game gets its own repository, `sample`, next to the engine's in
`isomancy-project/`. It replaces the `sample` crate in the engine.

1. Move the engine's `sample` to `app`. This tests the interface while the old
   demo still exists.
2. Create the new project in `isomancy-project/` with `isomancy new sample
   --engine-path isomancy`.
3. Write the game's PRD and get it approved before adding game code. The
   [game rules](2026-11-30-v1-design.md#game-rules) move there, and the v1
   design links to them.
4. Move the demo code that is still useful, along with its tests.
5. Once the new project runs, remove `sample` from the engine. Update everything
   that refers to it, including the architecture, crate charters, README,
   `AGENTS.md`, `.claude/agents` and VS Code tasks.

While v1 is being developed, the game uses the local engine. Its README explains
that both repositories must be next to each other. For the v1 release, it
switches to a Git tag.

## Testing

- **`app`:** tests create a `Context` without a window, and run a small game's
  `new` and `update`. They also cover converting scroll input. The window itself
  is tested by running the demo.
- **CLI:** unit tests cover names, engine paths, filling in templates, reading
  `cargo metadata` output, the `doctor` checks and choosing the version for
  `update`. Another test calls clap's `debug_assert`, which finds conflicting
  commands.
- **A complete project:** an ignored test creates a project in a temporary
  directory using the local engine. It checks that the project uses its own
  changed `BASE_VIEW_HEIGHT`, passes `cargo fmt --check` and has no Clippy
  warnings. It is ignored by default because it builds the whole engine.
- **Failures:** tests check that an existing directory is not changed, that a
  failed `new` leaves no directory behind, and that running it in a workspace
  does not change that workspace. A failed `init` leaves only the files that
  were there before, and `init` does not replace a project.
- **Before the release:** run `setup.sh`, then create and run a project with
  `--engine-path`. After publishing the engine's first version tag, `v0.1.0`,
  repeat this without `--engine-path`. Also run `isomancy update 0.1.0`, and
  `isomancy update` without a version.

## Order of work

1. Use the `setup` repository in the engine, with a camera that works for any
   basis. Most of this is already done, but not committed.
2. Add `app`, with its charter, and use it in the engine's `sample`.
3. Add `isomancy new`.
4. Add `--version`, `--help`, `doctor` and `update`.
5. Add `setup.sh`, `isomancy init` and the game's README, and update the
   engine's README.
6. Create the new `sample` project and write its PRD. After it is approved, move
   the demo code and remove the old crate.
7. The author publishes `v0.1.0` and runs the last release check.

## Technical findings

These were tested with throwaway projects:

- A project could copy `isomancy-setup` from Cargo's download and use its own
  values. This worked with a local engine and a Git engine, even though
  `Cargo.lock` was created before `[patch]` was added. Neither project had
  Clippy warnings.
- `[patch]` is enough for the engine to use the project's copy. The game only
  needs its own `isomancy-setup` dependency if it uses the crate directly,
  instead of through `isomancy::setup`.
- A game's `isomancy-setup` with version 0.2.0 still replaced the default.
- Using a different URL for `isomancy-math` in the game's `isomancy-setup`
  caused 149 errors in `render`.
- When run inside a workspace, `cargo new` added the new package to it.
- On Linux, a running CLI replaced itself with both a newer and an older version
  using `cargo install`. With an unknown tag, the installed version did not
  change.
- With the camera fix, all camera tests passed for the default hex grid, one
  twice as large, and an orthogonal grid. Some mesh tests still failed for the
  last two. This is left for milestone 7, when game meshes leave the engine.
- The `v0.1.0` release was tested with a temporary `CARGO_INSTALL_ROOT`.
  `setup.sh` installed the CLI. `isomancy new` created a project that uses the
  engine's tag `v0.1.0`, and `isomancy doctor` passed. `isomancy update 0.1.0`
  replaced the local build with the release. `isomancy update` then found no
  newer release, and `isomancy update 9.9.9` failed without changing the
  installed version.

## Publishing on crates.io later

This is not part of v1, but it would change some decisions in this design:

- Published crates cannot depend on crates that are only on Git.
  `isomancy-math`, `isomancy-setup` and all engine crates would have to be
  published first.
- Games would use `[patch.crates-io]`. Dependencies would then need a `version`,
  and the version of each game's `isomancy-setup` would have to be compatible
  with it. Today, it can be anything.
- `cargo install isomancy` only works if the `isomancy` package contains the
  command. Today, that package is the engine library, and the command is in
  `isomancy-cli`. Either the command would be installed with `cargo install
  isomancy-cli`, or the packages would have to be reorganized.

## Left to the builder

- How the code is split into modules and functions.
- The exact messages, and which small crates are used to read JSON or create
  temporary directories.
