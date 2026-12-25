# Component derive design

**Status:** Approved · **Date:** 2026-12-23

## Intent

Many components are thin wrappers that give an existing type a name, such as
`struct Facing(pub Rotation3D<WorldSpace>)`. `#[derive(Component)]` writes the
conversions between such a wrapper and its contents.

**Goals:**

- One derive gives a tuple struct its conversions.
- A borrow of one field among several is generated only on request.
- An unsupported use fails to compile, with an error that says why.

**Not part of this change:** `Deref` and `DerefMut`, which would blur the
wrapper and its contents; arithmetic, `Display` or serde; structs with named
fields; and rewriting existing components to use the derive. `Facing` becomes
the wrapper above and moves to `subsys::mesh` in a separate change.

**This change fails if** a type needs the derive to be stored in a `World`, or
if adding the derive to one type changes how another behaves.

## What it generates

| Struct | `From`, both ways | `AsRef` and `AsMut` |
| ------ | ----------------- | ------------------- |
| `Facing(A)` | `A` | `A` |
| `Foo(A, B)` | `(A, B)` | Only for fields marked `#[as_ref]` |

```rust
#[derive(Component)]
struct Facing(pub Rotation3D<WorldSpace>);

#[derive(Component)]
struct Foo(#[as_ref] pub Bar, pub Baz);

let facing = Facing::from(rotation);
let rotation: Rotation3D<WorldSpace> = facing.into();

let foo = Foo::from((bar, baz));
let bar: &Bar = foo.as_ref();
let (bar, baz) = foo.into();
```

- `#[as_ref]` generates both `AsRef` and `AsMut` for its field.
- On a struct with one field, `#[as_ref]` is allowed and changes nothing.
- Generic structs work, such as `Color<T: Num>([T; 4])`. Each impl repeats the
  struct's parameters, bounds and `where` clause. Each concrete type is its own
  component: a query for `Color<f32>` does not find a `Color<u8>`.
- The conversions ignore field visibility. A type whose private fields protect
  a rule should not use the derive, because `From` and `AsMut` bypass it.

## Errors

The macro rejects these at the struct or attribute that causes them:

- enums, unions, unit structs, empty tuple structs and structs with named
  fields. The message adds that the type is already a component without the
  derive;
- a single field that is just a type parameter or a reference to one, such as
  `Wrapper<T>(T)`. Rust's orphan rule forbids `From<Wrapper<T>> for T`;
- `#[as_ref]` with arguments, or twice on one field.

`Wrapper<T>(Box<T>)` breaks the same orphan rule, but the compiler reports it.

Marking two fields of the same type is left to the compiler, which reports
conflicting implementations. The macro cannot detect this reliably: it sees
only names, and `WorldPoint` and `WorldVector` are aliases for one type. The
generated impls carry the field's span, so the error points at the field.

## Where it lives

- A new proc-macro crate, `isomancy-core-derive`, in `core/derive/`. Rust
  requires derive macros to have their own crate.
- `core::ecs` re-exports the macro next to the `Component` trait. One
  `use isomancy::core::ecs::Component;` imports both.
- The generated code names only `::std` items and the struct's own types, so it
  works through the facade.
- `syn`, `quote` and `proc-macro2` become direct dependencies, in versions that
  `Cargo.lock` already contains.

The `Component` trait and its blanket impl do not change, and the derive does
not implement the trait. It is optional.

This needs an exception to [golden
rule 1](../../architecture.md#the-golden-rules-this-is-the-whole-point): `core`
may depend on its own derive crate. That crate depends on no engine crate, so
no cycle can form.

## Approaches

| Approach | Trade-off | Result |
| -------- | --------- | ------ |
| Our own derive | One short derive with our own rules and errors, but a crate to maintain | **Chosen** |
| `derive_more` | No macro to maintain, but four derives per type, and each author must know when to leave out `AsRef` and `AsMut` | Rejected |

For structs with several fields, `AsRef` for every field was also considered.
It breaks `Movement(WorldVector, WorldVector)`, and adding a field could break
a struct that worked before. Marking fields avoids both.

## Tests

- **Conversions** in `core/src/ecs/tests.rs`: one field, two fields of one
  type, two of different types, a marked field, a generic struct with bounds, a
  `where` clause and a const parameter, and a derived component stored in a
  `World`.
- **Errors** as `compile_fail` doctests in the derive crate, which need no new
  dependency. They prove that the code is rejected. Unit tests in the derive
  crate check the messages.

## Docs to update

- [architecture.md](../../architecture.md): the workspace tree, the dependency
  map, the layer table and golden rule 1.
- [The core charter](../../crates/core.md): the API surface and dependencies.
- The `core::ecs` module docs.
