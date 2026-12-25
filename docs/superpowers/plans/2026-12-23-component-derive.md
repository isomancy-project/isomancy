# Component derive implementation plan

> **For agentic workers:** the author writes the code of this change themselves,
> to learn it. Agents write only the tests and the documentation, as [Who does
> what](#who-does-what) says. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `#[derive(Component)]` generates the conversions between a tuple
struct and its contents.

**Architecture:** A new proc-macro crate, `isomancy-core-derive`, parses the
struct and generates the impls. `core::ecs` re-exports the macro next to the
`Component` trait, which does not change.

**Tech Stack:** Rust 2021, `syn` 2, `quote` 1, `proc-macro2` 1.

**Spec:** [Component derive design](../specs/2026-12-23-component-derive-design.md)

## Who does what

- **Claude** writes the failing tests and every change to Markdown files, and
  reviews the code when asked.
- **The author** writes all other code: the crate, the manifests, the macro and
  its doc comments with their doctests. They may hand over a single step.
- The tests of a task do not compile until its code exists, so they share one
  commit. The author commits, or asks Claude to.

## Global constraints

- Follow [CONVENTIONS.md](../../../CONVENTIONS.md) and
  [AGENTS.md](../../../AGENTS.md). Use the `write-code` skill for all code.
- `Cargo.lock` gains only `isomancy-core-derive`. `syn` stays at the 2.x version
  it already contains.
- Generated code names only `::std` items and the struct's own types. Each impl
  has `#[automatically_derived]`.
- `Component` and its blanket impl do not change. No existing component starts
  to use the derive, including `Facing`.
- Before each commit, `cargo fmt --all --check`, `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` must pass.
- Each commit contains its tests, code and docs. Do not push.

## Review focus

1. **A struct written by a `macro_rules!` macro** hides its field type in an
   invisible group. It must work, and a bare parameter must still be detected
   (Task 1).
2. **Names in scope that shadow the standard ones**, such as a game's own `From`
   trait or `std` module, must not break the generated code (Task 1).
3. **A private type inside a public wrapper** must compile without warnings
   (Task 1).
4. **Two marked fields whose types are aliases of one type** must fail to
   compile, not pick one (Task 2).
5. **Several fields, none marked,** must get no `AsRef` at all (Task 2).

## Files

| File | Purpose |
| ---- | ------- |
| `core/derive/Cargo.toml` | The proc-macro crate |
| `core/derive/src/lib.rs` | The macro's docs, its entry point and the code generation |
| `core/derive/src/tests.rs` | The error messages |
| `core/src/ecs/mod.rs` | Re-exports the macro and documents it |
| `core/src/ecs/tests.rs` | The conversions, used as a game would use them |

## Task 1: Conversions with `From`

**Files:**

- Create: `core/derive/Cargo.toml`, `core/derive/src/lib.rs`,
  `core/derive/src/tests.rs`
- Modify: `Cargo.toml`, `Cargo.lock`, `core/Cargo.toml`, `core/src/ecs/mod.rs`,
  `docs/architecture.md`, `docs/crates/core.md`, `.claude/agents/core-agent.md`
- Test: `core/src/ecs/tests.rs`

**Interfaces:**

- Produces: `isomancy_core::ecs::Component`, now both the trait and the derive
  macro.
- Produces, private to the derive crate:
  `fn expand(input: &DeriveInput) -> syn::Result<proc_macro2::TokenStream>`.

- [x] **Step 1: Add the crate.** Name it `isomancy-core-derive`, with
  `proc-macro = true`, the inherited workspace fields and `[lints] workspace =
  true`, as in `core/Cargo.toml`. In the root `Cargo.toml`, add `core/derive`
  to `members` and `syn = "2"`, `quote = "1"` and `proc-macro2 = "1"` to
  `[workspace.dependencies]`. `core` depends on it by path. `lib.rs` contains
  the entry point below and an `expand` that returns an empty `TokenStream`.

  ```rust
  #[proc_macro_derive(Component)]
  pub fn derive_component(input: proc_macro::TokenStream) -> proc_macro::TokenStream
  ```

  It turns an `Err` from `expand` into a compile error. In `core/src/ecs/mod.rs`,
  add `pub use isomancy_core_derive::Component;`.

- [x] **Step 2: Write the failing conversion tests** in `core/src/ecs/tests.rs`.
  Import `super::Component`.

  ```rust
  #[derive(Component, Debug, PartialEq)]
  struct Angle(f32);

  #[derive(Component)]
  struct Movement([f32; 3], [f32; 3]);

  #[derive(Component)]
  struct Named(String, u32);

  #[derive(Component)]
  struct Color<T: Copy>([T; 4]);

  #[derive(Component)]
  struct Grid<T, const N: usize>([T; N], usize)
  where
      T: Copy;

  #[derive(Component)]
  struct Label<'a>(&'a str);

  #[derive(Component)]
  struct Tagged<T>(u32, T);
  ```

  | Test | Asserts |
  | ---- | ------- |
  | `one_field_converts_both_ways` | `Angle::from(0.5)` equals `Angle(0.5)`, and `f32::from` returns `0.5` |
  | `fields_of_one_type_keep_their_order` | `Movement::from(([1.0; 3], [2.0; 3]))` has `[1.0; 3]` in `.0`, and converts back to the same tuple |
  | `fields_of_different_types_convert_as_a_tuple` | `("a".to_string(), 1)` survives the round trip through `Named` |
  | `generic_structs_convert` | `[1_u8, 2, 3, 4]` survives `Color`, `([1_u8, 2], 7)` survives `Grid`, and `"x"` survives `Label` |
  | `a_bare_type_parameter_is_allowed_among_several_fields` | `(1, "x")` survives the round trip through `Tagged` |
  | `a_derived_component_is_stored_like_any_other` | After `world.insert(e, Angle(0.5))`, `world.get::<Angle>(e)` is `Some(&Angle(0.5))` |
  | `a_struct_from_a_macro_converts` | A `macro_rules!` macro taking `$name:ident, $inner:ty` declares `Mass(f32)`; `2.0` survives the round trip |
  | `shadowed_names_do_not_matter` | In a module that declares `trait From {}` and an empty `mod std {}`, a derived `Shadowed(pub u8)` converts from and to `3` |
  | `a_private_type_can_be_wrapped` | `pub struct Open(Secret)`, with a private `struct Secret;`, compiles and converts both ways |

- [x] **Step 3: Write the failing error tests** in `core/derive/src/tests.rs`,
  with a helper that parses a `&str`, calls `expand` and returns the error's
  text.

  | Test | Input | Exact message |
  | ---- | ----- | ------------- |
  | `other_shapes_are_rejected` | `enum E { A }`, `union U { a: u8 }`, `struct S;`, `struct S();`, `struct S { a: u8 }` | `` `#[derive(Component)]` needs a tuple struct with at least one field; any other `'static` type is already a component without it `` |
  | `a_bare_type_parameter_is_rejected` | `struct W<T>(T);`, `struct W<T: 'static>(&'static T);` | `` Rust does not allow `From<W<T>>` for a bare type parameter; wrap a concrete type or one that contains the parameter, such as `Vec<T>` `` |

  The second message names the real struct and parameter instead of `W` and `T`.

- [x] **Step 4: Check that they fail.** Run `cargo test -p isomancy-core-derive`:
  both tests fail because `expand` returns `Ok`. Run
  `cargo test -p isomancy-core`: it fails to compile with E0277 or E0308,
  because the `From` impls are missing.

- [x] **Step 5: Implement `expand`.**
  - The contents are the field's type for one field, and a tuple of all field
    types otherwise. Generate `From` from the contents and back.
  - `Generics::split_for_impl` supplies the parameters, bounds and `where`
    clause.
  - Before comparing a single field's type with the type parameters, look
    through `Type::Reference`, `Type::Paren` and `Type::Group`. `Group` is the
    invisible one that `macro_rules!` adds.
  - Point errors at the struct's name, or at the field's type for a bare
    parameter.

- [x] **Step 6: Document the macro.** Its doc comment describes the conversions
  and warns that they bypass private fields. Add one doctest that converts a
  struct, and a `compile_fail` doctest for a struct with named fields. Mention
  the derive in the `core::ecs` module docs, under **Component**.

- [x] **Step 7: Check that the tests pass** with the commands from the global
  constraints. `git diff Cargo.lock` shows only the new crate and `core`'s
  dependency on it.

- [x] **Step 8: Update the docs.**
  - `docs/architecture.md`: add `core/derive/` to the workspace tree, a `core
    --> derive` edge to the dependency map, and the crate to the layer table
    with `syn`, `quote` and `proc-macro2`. Golden rule 1 gains the exception
    from the [spec](../specs/2026-12-23-component-derive-design.md#where-it-lives).
  - `docs/crates/core.md`: extend `Component` in the API surface, and list the
    crate under internal dependencies.
  - `.claude/agents/core-agent.md`: the agent also owns `core/derive/`. Rule 1
    links to golden rule 1 for the exception.

- [x] **Step 9: Commit** as `feat(core): Derive conversions for components`.

## Task 2: Borrows with `AsRef` and `AsMut`

**Files:**

- Modify: `core/derive/src/lib.rs`, `docs/crates/core.md`
- Test: `core/src/ecs/tests.rs`, `core/derive/src/tests.rs`

**Interfaces:**

- Consumes: `expand` and the test structs from Task 1.
- Produces: the `#[as_ref]` field attribute, declared with
  `attributes(as_ref)` on the macro.

- [x] **Step 1: Declare the attribute** on the macro, so that the tests can use
  it. Mark the first field of `Named`: `struct Named(#[as_ref] String, u32);`.

- [x] **Step 2: Write the failing borrow tests** in `core/src/ecs/tests.rs`.

  | Test | Asserts |
  | ---- | ------- |
  | `one_field_is_borrowed_without_a_marker` | For `Angle(0.5)`, `as_ref()` is `&0.5`; after `*angle.as_mut() = 1.5`, the angle equals `Angle(1.5)` |
  | `a_marked_field_is_borrowed` | For `Named("a", 1)`, pushing `'b'` through `as_mut()` makes `as_ref()` return `"ab"` and leaves `.1` at `1` |
  | `a_marker_on_a_single_field_changes_nothing` | A derived `Marked(#[as_ref] u8)` compiles, and `Marked(3).as_ref()` is `&3` |

- [x] **Step 3: Write the failing error tests** in `core/derive/src/tests.rs`.

  | Test | Input | Exact message |
  | ---- | ----- | ------------- |
  | `marker_arguments_are_rejected` | `struct F(#[as_ref(mut)] u8, u8);` | `` `#[as_ref]` takes no arguments `` |
  | `a_repeated_marker_is_rejected` | `struct F(#[as_ref] #[as_ref] u8, u8);` | `` `#[as_ref]` is already set on this field `` |

- [x] **Step 4: Check that they fail.** The derive crate's new tests fail
  because `expand` returns `Ok`. `core`'s tests do not compile, because
  `as_ref` and `as_mut` are missing.

- [x] **Step 5: Implement the borrows.** Generate `AsRef` and `AsMut` for a
  single field and for every marked field. Use `quote_spanned!` with the field
  type's span, so that a conflict between two marked fields points at them.

- [x] **Step 6: Document `#[as_ref]`** in the macro's doc comment, with a
  doctest that borrows a marked field and these `compile_fail` doctests:
  - two marked fields, of types `A` and `B` that are both aliases of `u8`;
  - `as_ref()` on a struct with two unmarked fields.

  Check once that each fails for the intended reason: compile it as an ordinary
  doctest and read the error. Expect E0119 for the first and E0599 for the
  second.

- [x] **Step 7: Check that everything passes** with the commands from the global
  constraints. Add `#[as_ref]` to `Component` in `docs/crates/core.md`.

- [x] **Step 8: Commit** as `feat(core): Derive borrows for components`.
