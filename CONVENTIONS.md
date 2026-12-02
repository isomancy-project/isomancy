# Coding & documentation conventions

House rules for this repo - for human contributors and their coding agents
alike. **Follow them whenever possible.** They are guidelines in service of
readable, reviewable code, not dogma: when a rule would genuinely hurt clarity,
break it and say why (a comment, or the PR description).

The single best reference is the **existing code** - match the style of the
module you are editing. The crate layout and layering are covered in
[docs/architecture.md](docs/architecture.md), and working rules in
[AGENTS.md](AGENTS.md); this file is about *how the code and prose read*.

## Code structure

- **≤ 100 characters per line.** Enforced by rustfmt (`max_width`) and
  [.editorconfig](.editorconfig). Run `cargo fmt` before committing.
- **≤ 3 levels of nesting** inside a function. Prefer, in order: early
  `return` / guard clauses, the `?` operator, iterator chains, and - when it is
  still deep - **extracting a private, well-named helper**. Deep nesting is the
  signal to extract, not to indent further.
- **≤ ~100 lines per code entity** (function, method, `impl` block body). Short,
  single-purpose units that fit on a screen. If it does two things, split it.
- **≤ ~1000 lines per file.** Past that, break the file into focused modules.
- **One responsibility per function.** Factor shared logic into private reusable
  helpers rather than copy-pasting; keep the public surface small.

The `~` limits are soft - 105 lines is fine, 250 is not. Use judgement; the
point is "short and obvious", not a linter game.

## Naming

- **Descriptive and intention-revealing.** A reader should infer purpose from
  the name without chasing the definition. Prefer `remaining_cooldown` over `rc`.
- **Standard Rust casing:** `snake_case` for functions/variables/modules,
  `UpperCamelCase` for types/traits, `SCREAMING_SNAKE_CASE` for consts/statics.
- **Booleans read as predicates:** `is_alive`, `has_component`, `should_wrap`.
- **Avoid abbreviations** except established idioms (`ctx`, `id`, `dt`, `idx`).
  Single-letter names only in tight, conventional scopes (loop/iterator
  variables, short math: `q`, `r`, `x`, `y`).

## Rust specifics

- **Library code prefers `Option`/`Result` over panics.** Panic only on a
  genuine invariant violation, and document it under a `# Panics` doc section.
- **Borrow before clone.** Avoid needless `.clone()` / allocation in hot paths.
- **Private by default.** Expose the minimum; let consumers pull items public.
- **Doc every public item.** `//!` module docs explain the concept and the
  "why"; `///` item docs say what it does and any edge cases. Examples in doc
  comments are run as doctests - keep them compiling.
- **Zero warnings.** `cargo build`, `cargo clippy --all-targets`, and
  `cargo fmt --check` are clean before a commit.
- **Tests sit beside the code they test.** Put a module's code in
  `src/<module>/mod.rs` and its tests in `src/<module>/tests.rs`, and end
  `mod.rs` with `#[cfg(test)] mod tests;`. Tests for the crate root go in
  `src/tests.rs`. Test behaviour and edge cases, not just the happy path. The
  tests still in `core/tests/` and `subsys/tests/` have not been moved yet; put
  new tests beside the code.

## Documentation & Markdown

- **Wrap prose at ~80 columns.** Keeps diffs readable and matches the existing
  docs. (Code blocks and tables may exceed this.)
- **One idea per sentence; link generously.** Reference files with relative
  links, e.g. `[core.md](docs/crates/core.md)`, and line ranges where useful.
- **Blank line around** headings, lists, and fenced code blocks. Give every
  code fence a language tag (` ```rust `, ` ```bash `).
- **Sentence-case headings**, `-` for bullet lists, and no trailing punctuation
  in headings.
- **Docs are the source of truth for intent.** When code and a design doc
  diverge, update the doc in the same change - stale docs are worse than none.
- **One source of truth; link, don't copy.** State each design fact in exactly
  one canonical doc and reference it from elsewhere with a relative link. A
  one-line orienting summary that then links to the detailed source is fine; a
  verbatim duplicated paragraph is not. When two docs drift apart, the copy is
  the bug - collapse it back to a link. (`AGENTS.md`/`CLAUDE.md` already work
  this way: they import or link rather than restate.)

## Commits

Conventional-commits style, enforced by [.gitlint](.gitlint): a typed subject
(`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`, …), ≤ 72 chars, no trailing
period, body wrapped at 72. Keep each commit one logical change.

## What is (and isn't) enforced automatically

| Rule | Tool |
| ---- | ---- |
| Line length, formatting | `cargo fmt` / rustfmt, `.editorconfig` |
| No warnings | `cargo clippy --all-targets`, `cargo build` |
| Commit message shape | `gitlint` |
| Nesting depth, entity/file length, naming | **Reviewer + agent judgement** |

The last row is not machine-checked by default (though some clippy lints, e.g.
`too_many_lines`, can help) - it is on the author and reviewer to uphold.

CI runs the automatic checks on every pull request and on `master`; see
[.github/workflows/ci.yml](.github/workflows/ci.yml).
