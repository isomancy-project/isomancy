//! Tests for the errors the derive reports. `core::ecs` tests the generated code.

use super::expand;

/// The message `expand` rejects `source` with.
fn error(source: &str) -> String {
    let input = syn::parse_str(source).expect("the source is a valid type");
    let error = expand(&input).expect_err("the derive rejects the type");
    error.to_string()
}

#[test]
fn other_shapes_are_rejected() {
    let sources = [
        "enum E { A }",
        "union U { a: u8 }",
        "struct S;",
        "struct S();",
        "struct S { a: u8 }",
    ];
    for source in sources {
        assert_eq!(
            "`#[derive(Component)]` needs a tuple struct with at least one field; \
             any other `'static` type is already a component without it",
            error(source),
            "{source}"
        );
    }
}

#[test]
fn a_bare_type_parameter_is_rejected() {
    for source in ["struct W<T>(T);", "struct W<T: 'static>(&'static T);"] {
        assert_eq!(
            "Rust does not allow `From<W<T>>` for a bare type parameter; wrap a concrete type \
             or one that contains the parameter, such as `Vec<T>`",
            error(source),
            "{source}"
        );
    }
}

#[test]
fn marker_arguments_are_rejected() {
    assert_eq!(
        "`#[as_ref]` takes no arguments",
        error("struct F(#[as_ref(mut)] u8, u8);")
    );
}

#[test]
fn a_repeated_marker_is_rejected() {
    assert_eq!(
        "`#[as_ref]` is already set on this field",
        error("struct F(#[as_ref] #[as_ref] u8, u8);")
    );
}
