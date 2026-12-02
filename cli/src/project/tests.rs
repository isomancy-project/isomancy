//! Tests for reading a project's Cargo metadata.

use std::fs;

use super::*;

/// The engine's own metadata. It uses the default `isomancy-setup` from Git.
fn engine_metadata() -> Metadata {
    load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))).unwrap()
}

#[test]
fn packages_are_found_by_name() {
    let metadata = engine_metadata();
    assert_eq!(1, named(&metadata, "isomancy-setup").len());
    assert_eq!(1, named(&metadata, "isomancy-math").len());
    assert!(named(&metadata, "no-such-package").is_empty());
}

#[test]
fn the_engine_does_not_use_its_own_setup() {
    assert!(!uses_own_setup(&engine_metadata()));
}

#[test]
fn a_subdirectory_loads_its_project() {
    let metadata = load(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").as_path()).unwrap();
    assert_eq!(engine_metadata().workspace_root, metadata.workspace_root);
}

#[test]
fn a_missing_manifest_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    assert!(load(temp.path()).is_err());
}

#[test]
fn an_invalid_manifest_includes_cargos_message() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("Cargo.toml"), "[package\n").unwrap();
    let err = load(temp.path()).unwrap_err();
    assert!(err.starts_with("cannot open "), "{err}");
    assert!(err.contains("Cargo.toml"), "{err}");
}

/// Writes the package `name` at `version` to `dir`, with an empty library and the
/// `dependencies` lines.
fn write_package(dir: &Path, name: &str, version: &str, dependencies: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n\n\
         [dependencies]\n{dependencies}"
    );
    fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    fs::write(dir.join("src/lib.rs"), "").unwrap();
}

/// A workspace whose members `a` and `b` use two versions of the package `dup`. Cargo makes
/// path dependencies inside the workspace members, and members need unique names, so the
/// `dup` directories are excluded.
fn workspace_with_two_versions(dir: &Path) {
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"a\", \"b\"]\n\
         exclude = [\"dup-1\", \"dup-2\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    write_package(&dir.join("dup-1"), "dup", "0.1.0", "");
    write_package(&dir.join("dup-2"), "dup", "0.2.0", "");
    write_package(
        &dir.join("a"),
        "a",
        "0.1.0",
        "dup = { path = \"../dup-1\" }\n",
    );
    write_package(
        &dir.join("b"),
        "b",
        "0.1.0",
        "dup = { path = \"../dup-2\" }\n",
    );
}

#[test]
fn a_single_package_is_found() {
    let metadata = engine_metadata();
    let setup = find_package(&metadata, "isomancy-setup").unwrap();
    assert_eq!("isomancy-setup", setup.name.as_str());
}

#[test]
fn a_missing_package_is_an_error() {
    let err = find_package(&engine_metadata(), "no-such-package").unwrap_err();
    assert!(err.contains("'no-such-package'"), "{err}");
}

#[test]
fn several_versions_of_a_package_are_an_error() {
    let temp = tempfile::tempdir().unwrap();
    workspace_with_two_versions(temp.path());
    let metadata = load(temp.path()).unwrap();
    assert_eq!(2, named(&metadata, "dup").len());

    let err = find_package(&metadata, "dup").unwrap_err();
    assert!(err.contains("'dup'"), "{err}");
}
