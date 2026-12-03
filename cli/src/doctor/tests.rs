//! Tests for `isomancy doctor`. Only the test of a real game needs the network.

use std::{fs, os::unix::process::ExitStatusExt, process::ExitStatus};

use tempfile::TempDir;

use super::*;

const ENGINE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// Creates a temporary directory outside every Cargo project, which is the case for the
/// system's temporary directory.
fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("cannot create a temporary directory")
}

fn engine_metadata() -> Metadata {
    load(Path::new(ENGINE_DIR)).unwrap()
}

/// The engine, checked as if it were a game. [`run`] refuses that, but the checks work on it.
fn engine_as_game<'a>(metadata: &'a Metadata, isomancy: &'a Package) -> Game<'a> {
    Game {
        dir: Path::new(ENGINE_DIR),
        metadata,
        isomancy,
    }
}

fn the_engine(metadata: &Metadata) -> &Package {
    named(metadata, "isomancy")[0]
}

/// The output of a command that exited with `code`.
fn output(code: i32, stdout: &str, stderr: &str) -> Output {
    Output {
        // A raw wait status keeps the exit code in its second byte.
        status: ExitStatus::from_raw(code << 8),
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

/// The output of `rustc --version` for `version`.
fn rustc(version: &str) -> Output {
    output(0, &format!("rustc {version} (abc 2026-01-01)\n"), "")
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// Creates the package `other` in `dir`, which does not use the engine.
fn write_other_package(dir: &Path) {
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/lib.rs"), "").unwrap();
}

#[test]
fn statuses_show_their_message() {
    assert_eq!("pass", Status::Pass.to_string());
    assert_eq!("info: why", Status::Info("why".into()).to_string());
    assert_eq!("fail: why", Status::Fail("why".into()).to_string());
}

#[test]
fn check_names_are_unique() {
    let mut names: Vec<_> = CHECKS.iter().map(|check| check.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(CHECKS.len(), names.len());
}

#[test]
fn new_enough_versions_are_reported() {
    let minimum = version("1.97.0");
    for actual in ["1.97.0", "1.98.0", "1.102.0-nightly"] {
        let Status::Info(message) = check_version(&minimum, &version(actual), "update".into())
        else {
            panic!("{actual} is not reported");
        };
        assert!(message.contains(actual), "{message}");
        assert!(message.contains("1.97.0"), "{message}");
    }
}

#[test]
fn old_versions_fail_with_the_given_message() {
    let minimum = version("1.97.0");
    // A pre-release comes before its release.
    for actual in ["1.96.0", "1.97.0-nightly"] {
        assert_eq!(
            Status::Fail("update".into()),
            check_version(&minimum, &version(actual), "update".into()),
            "{actual}"
        );
    }
}

#[test]
fn rustc_versions_are_read() {
    assert_eq!(Ok(version("1.97.0")), rustc_version(&rustc("1.97.0")));
    assert_eq!(
        Ok(version("1.102.0-nightly")),
        rustc_version(&rustc("1.102.0-nightly"))
    );
}

#[test]
fn unknown_rustc_output_is_an_error() {
    for stdout in ["", "rustc\n", "rustc one (abc 2026-01-01)\n"] {
        let err = rustc_version(&output(0, stdout, "")).unwrap_err();
        assert!(err.contains(stdout.trim()), "{err}");
    }
}

#[test]
fn a_failed_rustc_reports_its_error() {
    let err = rustc_version(&output(1, "", "no toolchain\n")).unwrap_err();
    assert_eq!("rustc failed: no toolchain", err);
}

#[test]
fn this_cli_matches_this_engine() {
    let metadata = engine_metadata();
    let status = check_cli(&engine_as_game(&metadata, the_engine(&metadata)));
    assert!(matches!(status, Status::Info(_)), "{status}");
}

/// Cargo refuses to build this test with a Rust older than the engine's `rust-version`, so
/// the installed Rust is always new enough here.
#[test]
fn the_installed_rust_is_new_enough() {
    let metadata = engine_metadata();
    let status = check_rust(&engine_as_game(&metadata, the_engine(&metadata)));
    assert!(matches!(status, Status::Info(_)), "{status}");
}

#[test]
fn engines_without_a_rust_version_fail() {
    let metadata = engine_metadata();
    let mut engine = the_engine(&metadata).clone();
    engine.rust_version = None;
    let Status::Fail(message) = check_rust(&engine_as_game(&metadata, &engine)) else {
        panic!("an engine without a rust-version passes");
    };
    assert!(message.contains("rust-version"), "{message}");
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

#[test]
fn the_engine_uses_one_math() {
    let metadata = engine_metadata();
    let status = check_math(&engine_as_game(&metadata, the_engine(&metadata)));
    assert_eq!(Status::Pass, status);
}

#[test]
fn two_copies_of_math_fail() {
    let temp = temp_dir();
    // Path dependencies inside a workspace become members, which need unique names.
    fs::write(
        temp.path().join("Cargo.toml"),
        "[workspace]\nmembers = [\"a\", \"b\"]\nexclude = [\"math-1\", \"math-2\"]\n\
         resolver = \"2\"\n",
    )
    .unwrap();
    write_package(&temp.path().join("math-1"), "isomancy-math", "0.1.0", "");
    write_package(&temp.path().join("math-2"), "isomancy-math", "0.2.0", "");
    let uses = |dir: &str| format!("isomancy-math = {{ path = \"../{dir}\" }}\n");
    write_package(&temp.path().join("a"), "a", "0.1.0", &uses("math-1"));
    write_package(&temp.path().join("b"), "b", "0.1.0", &uses("math-2"));
    let metadata = load(temp.path()).unwrap();
    let engine = engine_metadata();

    let Status::Fail(message) = check_math(&engine_as_game(&metadata, the_engine(&engine))) else {
        panic!("two copies of isomancy-math pass");
    };
    assert!(message.contains("isomancy-math"), "{message}");
}

/// The engine takes `isomancy-setup` from Git, as a game must not.
#[test]
fn the_engine_does_not_use_its_own_setup() {
    let metadata = engine_metadata();
    let Status::Fail(message) = check_setup(&engine_as_game(&metadata, the_engine(&metadata)))
    else {
        panic!("the engine's setup passes");
    };
    assert!(message.contains("[patch]"), "{message}");
}

#[test]
fn the_engine_is_not_a_game() {
    let err = find_isomancy(&engine_metadata()).unwrap_err();
    assert!(err.contains("isomancy new"), "{err}");
}

#[test]
fn projects_without_the_engine_are_not_games() {
    let temp = temp_dir();
    write_other_package(temp.path());
    let err = find_isomancy(&load(temp.path()).unwrap()).unwrap_err();
    assert!(err.contains("isomancy new"), "{err}");
}

#[test]
fn directories_outside_projects_are_not_games() {
    let temp = temp_dir();
    let err = run(temp.path()).unwrap_err();
    assert!(err.contains("isomancy new"), "{err}");
}

#[test]
fn broken_projects_report_cargos_message() {
    let temp = temp_dir();
    fs::write(temp.path().join("Cargo.toml"), "[package\n").unwrap();
    let err = run(temp.path()).unwrap_err();
    // Cargo's own message for the missing `]`.
    assert!(err.contains("unclosed table"), "{err}");
}

#[test]
#[ignore = "reads all engine dependencies"]
fn games_are_checked_from_any_subdirectory() {
    let temp = temp_dir();
    let engine = Path::new(ENGINE_DIR).canonicalize().unwrap();
    crate::new::run(temp.path(), "game", Some(&engine)).unwrap();
    let project = temp.path().join("game");
    let src = project.join("src");

    run(&src).unwrap();

    // Point the patch at another repository, so the engine's setup is used again.
    let manifest_path = project.join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    let (before, after) = manifest.split_once("[patch.\"").unwrap();
    let (_, after) = after.split_once('"').unwrap();
    let patched = format!("{before}[patch.\"https://example.com/setup\"{after}");
    fs::write(&manifest_path, patched).unwrap();

    assert!(run(&src).is_err());
    let metadata = load(&src).unwrap();
    let game = Game {
        dir: &src,
        metadata: &metadata,
        isomancy: find_isomancy(&metadata).unwrap(),
    };
    let Status::Fail(message) = check_setup(&game) else {
        panic!("a game without its own setup passes");
    };
    assert!(message.contains("[patch]"), "{message}");
}
