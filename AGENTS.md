# Contributor and agent guide

This guide is for people and coding agents. Keep tool-specific notes in that
tool's own file.

- **Purpose, setup and commands:** see [README.md](README.md).
- **Requirements, scope and milestones:** see [docs/PRD.md](docs/PRD.md).
- **Crate layout, dependency rules and frame flow:** see
  [docs/architecture.md](docs/architecture.md). Read [the golden
  rules](docs/architecture.md#the-golden-rules-this-is-the-whole-point) before
  adding a dependency or moving a type between crates.
- **Style rules:** follow [CONVENTIONS.md](CONVENTIONS.md) for all code and
  docs.

## Current state

The project is at an early stage, and many planned features do not exist yet.
Each crate's design and status are in its charter in
[docs/crates/](docs/crates/). Math is in the separate
[`isomancy-math`](https://github.com/isomancy-project/math) project. The demo
game is the separate [sample](https://github.com/isomancy-project/sample)
project.

The docs describe what is intended. The code may only implement part of it.

## Working rules

- **Build crates only when they are needed**, in
  [dependency order](docs/architecture.md#build-order).
- **Keep the ECS minimal**, as decided in
  [Q1](docs/PRD.md#9-open-questions).
- **Keep game-specific types in games.** Engine crates must not define a
  game's components, such as tiles, health or items.
- **Let the [sample game](https://github.com/isomancy-project/sample) drive the
  engine API.** Do not add abstractions only because they might be reused
  later.
- **Keep charters current.** Each is a short design note, not a PRD. Add one
  for each new crate or subsystem, and update it as its users' needs become
  clear.
- **List each new page** in [docs/SUMMARY.md](docs/SUMMARY.md), the sidebar
  of the documentation site.
- **Change math in its own project.** Then update the tag in
  [Cargo.toml](Cargo.toml).

## Open decisions

Do not settle an open decision by accident while implementing something. They
are listed in:

- [the PRD](docs/PRD.md#9-open-questions);
- [architecture.md](docs/architecture.md#open-questions-architecture-level);
- the crate charters.
