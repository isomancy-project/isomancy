//! Tests for `isomancy new` and `isomancy init`. Most need no network: they use a fake engine.

use std::process::Command;

use cargo_metadata::MetadataCommand;
use tempfile::TempDir;

use super::*;

const ENGINE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// Creates a temporary directory. The tests that create projects need it to be outside
/// every Cargo project, which is the case for the system's temporary directory.
fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("cannot create a temporary directory")
}

/// Creates the package `name` in `dir`, with an empty library and no dependencies.
fn write_package(dir: &Path, name: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n"
    );
    fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    fs::write(dir.join("src/lib.rs"), "").unwrap();
}

/// Creates an engine that is just a package called `isomancy`.
fn fake_engine(dir: &Path) {
    write_package(dir, "isomancy");
}

/// Runs `cargo` in `dir` and returns its standard error. Fails the test if Cargo fails.
fn run_cargo(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("cargo")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "cargo {args:?} failed:\n{stderr}");
    stderr
}

/// The names of the entries in `dir`, sorted.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn engine_names_are_reserved() {
    for name in ["isomancy", "isomancy-setup"] {
        let err = check_name(name).unwrap_err();
        assert_eq!(
            format!(
                "'{name}' is reserved for the engine; \
                 use a name that does not start with 'isomancy'"
            ),
            err
        );
    }
    assert_eq!(Ok(()), check_name("sample"));
}

#[test]
fn names_cannot_be_paths() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let parent = temp.path().join("parent");
    fake_engine(&engine);
    fs::create_dir(&parent).unwrap();

    for name in ["", ".", "..", "a/b", "../escape", "/abs", "a/", "./a"] {
        let expected = format!(
            "'{name}' is not a project name; use one name, without '/', and not '.' or '..'"
        );
        assert_eq!(Err(expected.clone()), check_name(name), "{name:?}");
        assert_eq!(Err(expected), run(&parent, name, Some(&engine)), "{name:?}");
    }

    assert_eq!(Vec::<String>::new(), entries(&parent));
    assert_eq!(["engine", "parent"], entries(temp.path()).as_slice());
}

#[test]
fn cargo_rejects_bad_names_and_leaves_nothing() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let parent = temp.path().join("parent");
    fake_engine(&engine);
    fs::create_dir(&parent).unwrap();

    for (name, reason) in [
        ("123", "the name cannot start with a digit"),
        ("-x", "invalid character `-`"),
    ] {
        let err = run(&parent, name, Some(&engine)).unwrap_err();
        assert!(
            err.starts_with(&format!("cannot create '{name}': error: ")),
            "{err}"
        );
        assert!(err.contains(reason), "{err}");
        assert!(
            err.ends_with("Fix the problem that Cargo reports, for example by using another name."),
            "{err}"
        );
    }

    assert_eq!(Vec::<String>::new(), entries(&parent));
}

#[test]
fn claiming_an_existing_directory_keeps_it() {
    let temp = temp_dir();
    let dir = temp.path().join("game");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("keep.txt"), "mine").unwrap();

    let result = claim_project_dir(&dir);

    assert_eq!(Some(already_exists(&dir)), result.err());
    assert_eq!(["keep.txt"], entries(&dir).as_slice());
    assert_eq!("mine", fs::read_to_string(dir.join("keep.txt")).unwrap());
}

#[test]
fn relative_paths_lead_to_the_engine() {
    let relative = |from, to| relative_path(Path::new(from), Path::new(to));
    assert_eq!(
        Path::new("../isomancy"),
        relative("/a/sample", "/a/isomancy")
    );
    assert_eq!(
        Path::new("../../../c/engine"),
        relative("/a/b/game", "/c/engine")
    );
}

#[test]
fn engine_paths_are_valid_toml() {
    let temp = temp_dir();
    let root = temp.path().canonicalize().unwrap();
    let engine = root.join("my \"new\" engine's");
    let project = root.join("other/game");
    fake_engine(&engine);
    write_package(&project, "game");

    let dependency = find_engine(&engine, &project).unwrap();
    assert_eq!(r#"path = "../../my \"new\" engine's""#, dependency);
    let manifest = fs::read_to_string(project.join("Cargo.toml")).unwrap();
    let manifest = format!("{manifest}\n[dependencies]\nisomancy = {{ {dependency} }}\n");
    fs::write(project.join("Cargo.toml"), manifest).unwrap();

    let metadata = MetadataCommand::new()
        .manifest_path(project.join("Cargo.toml"))
        .other_options(["--offline".to_string()])
        .exec()
        .unwrap();
    let found = metadata
        .packages
        .iter()
        .find(|package| package.name == "isomancy")
        .expect("the project does not depend on the engine");
    assert_eq!(engine.join("Cargo.toml"), found.manifest_path);
}

#[test]
fn control_characters_are_escaped() {
    assert_eq!(r#""a\"b\\c\u000Ad""#, toml_string("a\"b\\c\nd"));
}

#[test]
fn setup_is_added_to_the_manifest() {
    let manifest = "[package]\nname = \"game\"\n\n[workspace]\n\n[dependencies]\n";
    let expected = "[package]\nname = \"game\"\n\n[workspace]\nmembers = [\"setup\"]\n\n\
        [dependencies]\n\n\
        # The engine is built with this game's copy of isomancy-setup in setup/, instead of\n\
        # its own. Change the values there to set up the engine for this game.\n\
        [patch.\"https://example.com/setup\"]\nisomancy-setup = { path = \"setup\" }\n";
    assert_eq!(
        expected,
        patch_manifest(manifest, "https://example.com/setup")
    );
}

#[test]
fn existing_directories_are_not_changed() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let parent = temp.path().join("parent");
    fake_engine(&engine);
    fs::create_dir_all(parent.join("game")).unwrap();
    fs::write(parent.join("game/keep.txt"), "mine").unwrap();

    let err = run(&parent, "game", Some(&engine)).unwrap_err();

    assert_eq!(
        already_exists(&parent.canonicalize().unwrap().join("game")),
        err
    );
    assert_eq!(["keep.txt"], entries(&parent.join("game")).as_slice());
    assert_eq!(
        "mine",
        fs::read_to_string(parent.join("game/keep.txt")).unwrap()
    );
}

#[test]
fn a_failed_project_is_deleted() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let parent = temp.path().join("parent");
    fake_engine(&engine);
    fs::create_dir(&parent).unwrap();

    let err = run(&parent, "game", Some(&engine)).unwrap_err();

    assert_eq!(
        "no dependency to 'isomancy-setup' found; \
         use an engine version or path that has exactly one",
        err
    );
    assert_eq!(Vec::<String>::new(), entries(&parent));
}

#[test]
fn projects_are_not_created_inside_other_projects() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let outer = temp.path().join("outer");
    let parent = outer.join("inner");
    fake_engine(&engine);
    fs::create_dir_all(&parent).unwrap();
    fs::write(outer.join("Cargo.toml"), "[workspace]\n").unwrap();

    let err = run(&parent, "game", Some(&engine)).unwrap_err();

    assert!(
        err.starts_with("cannot create a game inside another Cargo project"),
        "{err}"
    );
    assert_eq!(
        "[workspace]\n",
        fs::read_to_string(outer.join("Cargo.toml")).unwrap()
    );
    assert_eq!(Vec::<String>::new(), entries(&parent));
}

#[test]
fn the_engine_path_must_contain_the_engine() {
    let temp = temp_dir();
    let empty = temp.path().join("empty");
    let other = temp.path().join("other");
    let parent = temp.path().join("parent");
    fs::create_dir_all(&empty).unwrap();
    write_package(&other, "not-isomancy");
    fs::create_dir(&parent).unwrap();

    let err = run(&parent, "game", Some(&empty)).unwrap_err();
    assert!(err.starts_with("cannot read '"), "{err}");
    assert!(err.contains("empty/Cargo.toml': "), "{err}");
    assert!(
        err.ends_with(
            "check that the path is the engine's root directory, \
             that its Cargo.toml is valid, and that Cargo is installed"
        ),
        "{err}"
    );

    let err = run(&parent, "game", Some(&other)).unwrap_err();
    assert!(
        err.ends_with("other' is not the isomancy engine; pass the engine's root directory"),
        "{err}"
    );

    assert_eq!(Vec::<String>::new(), entries(&parent));
}

#[test]
fn the_readme_names_the_game_and_explains_the_setup() {
    let readme = readme_contents("game");
    assert!(readme.starts_with("# game\n"), "{readme}");
    assert!(readme.contains(env!("CARGO_PKG_REPOSITORY")), "{readme}");
    for text in ["cargo run", "isomancy doctor", "setup/", "[patch]"] {
        assert!(readme.contains(text), "the README does not mention {text}");
    }
    assert!(!readme.contains("{{"), "{readme}");
}

#[test]
fn init_names_the_game_after_the_directory() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let dir = temp.path().join("isomancy-game");
    fake_engine(&engine);
    fs::create_dir(&dir).unwrap();

    let err = init(&dir, Some(&engine)).unwrap_err();

    assert_eq!(
        "the game is named after its directory: 'isomancy-game' is reserved for the engine; \
         use a name that does not start with 'isomancy'",
        err
    );
    assert_eq!(Vec::<String>::new(), entries(&dir));
}

#[test]
fn init_does_not_replace_a_project() {
    for entry in PROJECT_ENTRIES {
        let temp = temp_dir();
        let engine = temp.path().join("engine");
        let dir = temp.path().join("game");
        fake_engine(&engine);
        fs::create_dir(&dir).unwrap();
        if entry == "src" || entry == "setup" {
            fs::create_dir(dir.join(entry)).unwrap();
        } else {
            fs::write(dir.join(entry), "mine").unwrap();
        }

        let err = init(&dir, Some(&engine)).unwrap_err();

        assert!(
            err.contains(&format!("/game/{entry}' already exists; ")),
            "{err}"
        );
        assert_eq!([entry], entries(&dir).as_slice());
    }
}

#[test]
fn init_does_not_create_games_inside_other_projects() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let dir = temp.path().join("outer/game");
    fake_engine(&engine);
    fs::create_dir_all(&dir).unwrap();
    fs::write(temp.path().join("outer/Cargo.toml"), "[workspace]\n").unwrap();

    let err = init(&dir, Some(&engine)).unwrap_err();

    assert!(
        err.starts_with("cannot create a game inside another Cargo project"),
        "{err}"
    );
    assert_eq!(Vec::<String>::new(), entries(&dir));
}

#[test]
fn a_failed_init_deletes_only_what_it_created() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let dir = temp.path().join("game");
    fake_engine(&engine);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("LICENSE"), "mine").unwrap();
    fs::write(dir.join("README.md"), "my readme").unwrap();
    fs::write(dir.join(".gitignore"), "*.log\n").unwrap();

    let err = init(&dir, Some(&engine)).unwrap_err();

    assert_eq!(
        "no dependency to 'isomancy-setup' found; \
         use an engine version or path that has exactly one",
        err
    );
    assert_eq!(
        [".gitignore", "LICENSE", "README.md"],
        entries(&dir).as_slice()
    );
    assert_eq!(
        "*.log\n",
        fs::read_to_string(dir.join(".gitignore")).unwrap()
    );
    assert_eq!("mine", fs::read_to_string(dir.join("LICENSE")).unwrap());
    assert_eq!(
        "my readme",
        fs::read_to_string(dir.join("README.md")).unwrap()
    );
}

#[test]
fn init_does_not_write_through_symlinks() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let dir = temp.path().join("game");
    let target = temp.path().join("elsewhere.md");
    fake_engine(&engine);
    fs::create_dir(&dir).unwrap();
    std::os::unix::fs::symlink(&target, dir.join("README.md")).unwrap();

    init(&dir, Some(&engine)).unwrap_err();

    assert!(!target.exists(), "the README was written through the link");
    assert_eq!(target, fs::read_link(dir.join("README.md")).unwrap());
}

#[test]
fn init_says_to_rename_the_directory() {
    let temp = temp_dir();
    let engine = temp.path().join("engine");
    let dir = temp.path().join("My Game");
    fake_engine(&engine);
    fs::create_dir(&dir).unwrap();

    let err = init(&dir, Some(&engine)).unwrap_err();

    assert!(err.starts_with("cannot create 'My Game': error: "), "{err}");
    assert!(
        err.ends_with("Fix the problem that Cargo reports, for example by renaming the directory."),
        "{err}"
    );
    assert_eq!(Vec::<String>::new(), entries(&dir));
}

#[test]
fn init_needs_a_directory_with_a_name() {
    assert_eq!(
        Err("the directory has no name; run 'isomancy init' in a directory that has one".into()),
        init(Path::new("/"), None)
    );
}

#[test]
#[ignore = "reads all engine dependencies"]
fn init_keeps_existing_files() {
    let temp = temp_dir();
    let dir = temp.path().join("game");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("README.md"), "my readme").unwrap();
    fs::write(dir.join("LICENSE"), "mine").unwrap();

    init(&dir, Some(&Path::new(ENGINE_DIR).canonicalize().unwrap())).unwrap();

    assert_eq!(
        "my readme",
        fs::read_to_string(dir.join("README.md")).unwrap()
    );
    assert_eq!("mine", fs::read_to_string(dir.join("LICENSE")).unwrap());
    assert!(dir.join("setup/src/lib.rs").is_file());
    assert!(uses_own_setup(&load(&dir).unwrap()));
}

#[test]
#[ignore = "builds the whole engine"]
fn a_new_project_uses_its_own_setup() {
    let temp = temp_dir();
    let parent = temp.path();
    std::os::unix::fs::symlink(
        Path::new(ENGINE_DIR).canonicalize().unwrap(),
        parent.join("engine-link"),
    )
    .unwrap();

    run(parent, "game", Some(Path::new("engine-link"))).unwrap();

    let project = parent.join("game");
    assert_eq!(
        readme_contents("game"),
        fs::read_to_string(project.join("README.md")).unwrap()
    );
    assert_eq!(
        [
            "Cargo.toml",
            "LICENSE-APACHE",
            "LICENSE-MIT",
            "clippy.toml",
            "src"
        ],
        entries(&project.join("setup")).as_slice()
    );
    run_cargo(&project, &["fmt", "--check"]);
    run_cargo(
        &project,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    );

    let setup_lib = project.join("setup/src/lib.rs");
    let original = fs::read_to_string(&setup_lib).unwrap();
    let changed = original.replace(
        "BASE_VIEW_HEIGHT: f32 = 16.0",
        "BASE_VIEW_HEIGHT: f32 = 20.0",
    );
    assert_ne!(
        original, changed,
        "BASE_VIEW_HEIGHT is not 16.0 in the setup"
    );
    fs::write(&setup_lib, changed).unwrap();
    let main = project.join("src/main.rs");
    let mut contents = fs::read_to_string(&main).unwrap();
    contents.push_str(
        "\n#[test]\nfn the_project_uses_its_own_setup() {\n    \
         assert_eq!(20.0, isomancy::setup::BASE_VIEW_HEIGHT);\n}\n",
    );
    fs::write(&main, contents).unwrap();

    run_cargo(&project, &["test"]);
}
