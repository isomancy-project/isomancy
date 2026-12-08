# Isomancy

A small, reusable 2.5D isometric game engine in Rust, built on
[`wgpu`](https://github.com/gfx-rs/wgpu) and
[`winit`](https://github.com/rust-windowing/winit), with a separate
[demo game](https://github.com/isomancy-project/sample). It is also
a project for learning how game engines work.

## Setup

Install [Rust](https://rustup.rs) with the `clippy` and `rustfmt` components.
Cargo downloads
[`isomancy-math`](https://github.com/isomancy-project/math) from GitHub.

Install the `isomancy` command from this repository. The script works from any
directory:

```bash
scripts/setup.sh
```

If another package already installed a command called `isomancy`, the script
says how to uninstall it. If your shell cannot find `isomancy` afterwards, it
says how to add Cargo's `bin` directory to `PATH`.

Create a game, then run it:

```bash
isomancy new my-game                                 # the released engine
isomancy new my-game --engine-path path/to/isomancy  # a local copy of it
cd my-game
cargo run
```

Without `--engine-path`, the game uses the engine release with the same version
as `isomancy`. To make an existing directory a game, such as a cloned
repository, run `isomancy init` in it instead. It keeps the files that are
already there. Run `isomancy doctor` in a game to check it, and
`isomancy --help` for the other commands.

Each game has its own copy of
[`isomancy-setup`](https://github.com/isomancy-project/setup) in `setup/`. It
holds values that the engine is built with, such as the world space. Cargo
builds `isomancy-setup` before the engine, and the `[patch]` section in the
game's `Cargo.toml` makes the engine use the game's copy. A game can therefore
change these values without changing the engine. The game's README says the
same. The rules for them are in the [setup
design](docs/superpowers/specs/2026-12-01-setup-design.md#the-default-setup-crate).

## Build and test

```bash
cargo build
cargo test
cargo test -p isomancy-core              # one crate
cargo test -p isomancy-core -- <filter>  # tests whose names match
cargo test -p isomancy-renderer -- --ignored  # rendering tests; need a GPU
cargo clippy --all-targets
cargo fmt --check
cargo doc --no-deps
scripts/docs-site.sh  # the docs site, in target/docs-site; needs mdbook, lychee, jq
```

VS Code tasks for these are in [.vscode/tasks.json](.vscode/tasks.json). The
versions of [mdBook](https://github.com/rust-lang/mdBook) and
[lychee](https://github.com/lycheeverse/lychee) that CI uses are in
[docs.yml](.github/workflows/docs.yml).

### Macro errors in VS Code

After you change the Rust toolchain, rust-analyzer may show
`proc macro server error: ... unsupported metadata version` on derives such as
`Pod` and `Zeroable`, even though `cargo build` works. Run
**rust-analyzer: Restart server** from the command palette.

## Usage

The demo game is the separate
[sample](https://github.com/isomancy-project/sample) project. Its
[README](https://github.com/isomancy-project/sample#run) explains how to run
it. See [src/lib.rs](src/lib.rs) for how to use the engine.

## Documentation

- [docs/PRD.md](docs/PRD.md): goals, scope, requirements and milestones
- [v1 design](docs/superpowers/specs/2026-11-30-v1-design.md): how v1 will be
  built
- [docs/architecture.md](docs/architecture.md): crate layout, dependency rules
  and frame flow
- [docs/crates/](docs/crates/): the design and status of each crate
- [CONVENTIONS.md](CONVENTIONS.md): code and documentation style
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
