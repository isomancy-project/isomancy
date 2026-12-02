# Isomancy

A small, reusable 2.5D isometric game engine in Rust, built on
[`wgpu`](https://github.com/gfx-rs/wgpu) and
[`winit`](https://github.com/rust-windowing/winit), with a demo game. It is also
a project for learning how game engines work.

## Setup

Install [Rust](https://rustup.rs) with the `clippy` and `rustfmt` components.
Cargo downloads
[`isomancy-math`](https://github.com/isomancy-project/math) from GitHub.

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
```

VS Code tasks for these are in [.vscode/tasks.json](.vscode/tasks.json).

### Macro errors in VS Code

After you change the Rust toolchain, rust-analyzer may show
`proc macro server error: ... unsupported metadata version` on derives such as
`Pod` and `Zeroable`, even though `cargo build` works. Run
**rust-analyzer: Restart server** from the command palette.

## Usage

Run the demo game:

```bash
cargo run -p sample
```

See [sample/src/main.rs](sample/src/main.rs) for its controls, and
[src/lib.rs](src/lib.rs) for how to use the engine.

## Documentation

- [docs/PRD.md](docs/PRD.md): goals, scope, requirements and milestones
- [v1 design](docs/superpowers/specs/2026-11-30-v1-design.md): how v1 will be
  built, and the rules of its game
- [docs/architecture.md](docs/architecture.md): crate layout, dependency rules
  and frame flow
- [docs/crates/](docs/crates/): the design and status of each crate
- [CONVENTIONS.md](CONVENTIONS.md): code and documentation style
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents

## License

MIT or Apache-2.0.
