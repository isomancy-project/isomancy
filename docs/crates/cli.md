# Charter - the `cli` tool (`isomancy-cli`)

**Status:** Draft · **Date:** 2026-12-01 · Part of
[architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It is expected to
> change as the tool is built.

**Layout.** `cli` is the crate `isomancy-cli` (at `cli/`). It builds the binary
`isomancy`. `main.rs` parses the command line, and each command has its own
module: `new/` (also for `init`), `doctor/` and `update/`. `project/` reads a
project's Cargo metadata for `new` and `doctor`, and `release/` reads the
engine's release tags for `update`. It is a tool, not a layer; the dependency
rule is in
[architecture.md](../architecture.md#the-command-line-tool).

## Responsibility (the one job)

`cli` creates and checks Isomancy games, and updates itself. It has four
commands:

- `isomancy new <name>` makes a game that depends on the engine and has its own
  copy of `isomancy-setup`, so the game can change the setup. The steps, the
  engine source and the checks are in the [setup
  design](../superpowers/specs/2026-12-01-setup-design.md#isomancy-new-name---engine-path-path).
- `isomancy init` makes the same game in the current directory, and keeps the
  files that are already there. The differences from `new` are in the [setup
  design](../superpowers/specs/2026-12-01-setup-design.md#isomancy-init---engine-path-path).
- `isomancy doctor` checks a game and the tools it needs. The checks are in the
  [setup
  design](../superpowers/specs/2026-12-01-setup-design.md#isomancy-doctor).
- `isomancy update [version]` replaces the installed `isomancy` with a release
  of the engine. It never changes a game. How it picks the release is in the
  [setup
  design](../superpowers/specs/2026-12-01-setup-design.md#isomancy-update-version).

Templates for `Cargo.toml`, `src/main.rs` and `README.md` are in
`cli/src/templates/`.

## Dependencies

- `clap` - command line parsing.
- `cargo_metadata` - reads `cargo metadata`, to find the setup and the engine.
- `cargo` and `git` are run as programs: `cargo init` and `cargo install`, and
  `git ls-remote` to read the engine's release tags. `doctor` runs
  `rustc --version`.
- `tempfile` - dev only, for the tests.

## Explicitly NOT `cli`'s job

- **No engine code.** It can be built and released alone.
- **No game rules.** The template game is only a starting point.
- **No changes to games after `new` or `init`.** `doctor` only reads a game, and
  `update` only replaces the tool. A game changes its engine version in its own
  `Cargo.toml`.

## Testing

Each module has its tests in its own `tests.rs`. They use temporary
directories and a fake engine, and run offline. Three ignored tests create a
game with the real engine: one builds it, one runs `doctor` on it, and one runs
`init` in a directory with files.
