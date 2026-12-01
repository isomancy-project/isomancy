# Charter - the `cli` tool (`isomancy-cli`)

**Status:** Draft · **Date:** 2026-12-01 · Part of [architecture.md](../architecture.md)

> A crate charter is a half-page design note, **not** a PRD. It is expected to
> change as the tool is built.

**Layout.** `cli` is the crate `isomancy-cli` (at `cli/`). It builds the binary
`isomancy`, in one file, `cli/src/main.rs`. It is a tool, not a layer; the
dependency rule is in
[architecture.md](../architecture.md#the-command-line-tool).

## Responsibility (the one job)

`cli` creates Isomancy projects. Today it has one command, `isomancy new <name>`.
It makes a game that depends on the engine and has its own copy of
`isomancy-setup`, so the game can change the setup. The steps, the engine
source and the checks are in the
[setup design](../superpowers/specs/2026-12-01-setup-design.md#isomancy-new-name---engine-path-path).

Templates for `Cargo.toml` and `src/main.rs` are in `cli/src/templates/`.

## Dependencies

- `clap` - command line parsing.
- `cargo_metadata` - reads `cargo metadata`, to find the setup and the engine.
- `cargo` and `git` are run as programs: `cargo init`, and `git ls-remote` to
  check that the release tag exists.
- `tempfile` - dev only, for the tests.

## Explicitly NOT `cli`'s job

- **No engine code.** It can be built and released alone.
- **No game rules.** The template game is only a starting point.
- **No other commands yet.** `doctor` and `update` are in the setup design, but
  they do not exist. Add them, and update this charter, when they are built.

## Testing

Unit tests are in `cli/src/tests.rs`. They use temporary directories and a fake
engine, and run offline. One ignored test builds a whole project with the real
engine, and needs `isomancy::app` (see the setup design).
