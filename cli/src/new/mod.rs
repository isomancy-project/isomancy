//! `isomancy new`: creates a game project.
//!
//! The project depends on the engine, from its release tag or from a local path. It also gets its
//! own copy of the engine's `isomancy-setup` in `setup/`, which the manifest patches in, so the
//! game can change its setup without forking the engine, and a README that explains this. If
//! any step fails, the half-made project is deleted again.

use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

use cargo_metadata::{Metadata, MetadataCommand};

use crate::project::{find_package, load, uses_own_setup};

/// The project's `Cargo.toml`, with `{{PROJECT_NAME}}` and `{{ISOMANCY_ORIGIN}}` to fill in.
const CARGO_TEMPLATE: &str = include_str!("../templates/Cargo.toml.template");
/// The project's `src/main.rs`, with `{{PROJECT_NAME}}` to fill in.
const MAIN_TEMPLATE: &str = include_str!("../templates/src/main.rs.template");
/// The project's `README.md`, with `{{PROJECT_NAME}}` and `{{ENGINE_REPOSITORY}}` to fill in.
const README_TEMPLATE: &str = include_str!("../templates/README.md.template");
/// The files of the setup's root directory that the copy needs, next to `src/`.
const SETUP_FILES: [&str; 4] = ["Cargo.toml", "clippy.toml", "LICENSE-MIT", "LICENSE-APACHE"];

/// Deletes an unfinished project when dropped. Set it to `None` to keep the project.
struct Cleanup<'a>(Option<&'a Path>);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        let Some(dir) = self.0.filter(|dir| dir.exists()) else {
            return;
        };
        if let Err(err) = fs::remove_dir_all(dir) {
            eprintln!(
                "cannot delete '{}': {err}; delete it by hand",
                dir.display()
            );
        }
    }
}

/// Creates the project `name` in `parent` and prints how to run it.
///
/// With `engine_path`, which is relative to `parent`, the project uses that local engine.
/// Otherwise it uses the release that matches this tool's version, which must exist.
/// The cheap checks run before anything is written, and a failure later deletes the project.
pub fn run(parent: &Path, name: &str, engine_path: Option<&Path>) -> Result<(), String> {
    let parent = parent.canonicalize().map_err(|err| {
        format!(
            "cannot open the directory '{}': {err}; \
             change to a directory that exists and that you can open",
            parent.display()
        )
    })?;
    let project_dir = parent.join(name);

    if is_inside_cargo_project(&parent) {
        return Err("cannot create a game inside another Cargo project; \
            change to a directory outside of it"
            .into());
    }
    check_name(name)?;
    if project_dir.exists() {
        return Err(already_exists(&project_dir));
    }
    // This waits for the network, so it comes after the cheap checks.
    let isomancy_origin = match engine_path {
        Some(path) => find_engine(&parent.join(path), &project_dir),
        None => check_release(
            env!("CARGO_PKG_REPOSITORY"),
            concat!("v", env!("CARGO_PKG_VERSION")),
        ),
    }?;

    let mut cleanup = claim_project_dir(&project_dir, name)?;

    let cargo_contents = CARGO_TEMPLATE
        .replace("{{PROJECT_NAME}}", name)
        .replace("{{ISOMANCY_ORIGIN}}", &isomancy_origin);
    let main_contents = MAIN_TEMPLATE.replace("{{PROJECT_NAME}}", name);
    write_file(&project_dir.join("Cargo.toml"), &cargo_contents)?;
    write_file(&project_dir.join("src/main.rs"), &main_contents)?;
    write_file(&project_dir.join("README.md"), &readme_contents(name))?;
    add_setup(&project_dir)?;
    cleanup.0 = None;

    println!("Created '{name}'. Run the game:");
    println!("cd {name}");
    println!("cargo run");
    Ok(())
}

/// The project's README.
fn readme_contents(name: &str) -> String {
    README_TEMPLATE
        .replace("{{PROJECT_NAME}}", name)
        .replace("{{ENGINE_REPOSITORY}}", env!("CARGO_PKG_REPOSITORY"))
}

/// Whether `dir` or one of its parents has a `Cargo.toml`. A game created there would become
/// part of that project.
fn is_inside_cargo_project(dir: &Path) -> bool {
    dir.ancestors().any(|dir| dir.join("Cargo.toml").exists())
}

/// Rejects the names that are not a single directory name, and the names that the engine
/// uses for its own crates.
fn check_name(name: &str) -> Result<(), String> {
    // `components()` hides a trailing `/` and a leading `./`, so compare the whole name.
    let is_one_component = Path::new(name)
        .components()
        .eq([Component::Normal(name.as_ref())]);
    if !is_one_component {
        return Err(format!(
            "'{name}' is not a project name; use one name, without '/', and not '.' or '..'"
        ));
    }
    if name == "isomancy" || name.starts_with("isomancy-") {
        return Err(format!(
            "'{name}' is reserved for the engine; use a name that does not start with 'isomancy'"
        ));
    }
    Ok(())
}

/// The error for a project directory that is already there.
fn already_exists(dir: &Path) -> String {
    format!(
        "'{}' already exists; use another name, or delete it first",
        dir.display()
    )
}

/// Creates the directory `dir` and runs `cargo init` in it. Fails if `dir` already exists.
///
/// The directory is created before the guard, so the guard can only ever delete a directory
/// that this function created. Once this returns, the guard lives in the caller.
fn claim_project_dir<'a>(dir: &'a Path, name: &str) -> Result<Cleanup<'a>, String> {
    fs::create_dir(dir).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            return already_exists(dir);
        }
        format!(
            "cannot create '{}': {err}; check permissions and free space, \
             or use a shorter name",
            dir.display()
        )
    })?;
    let cleanup = Cleanup(Some(dir));
    let output = Command::new("cargo")
        .arg("init")
        .arg("--quiet")
        // One argument, so that a name that starts with `-` is not an option.
        .arg(format!("--name={name}"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("cannot run 'cargo init': {err}; install Cargo"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cannot create '{name}': {}\nFix the problem that Cargo reports, \
             for example by using another name.",
            message.trim()
        ));
    }
    Ok(cleanup)
}

/// The path that leads from the directory `from` to `to`. Both must be absolute
/// and must not contain symlinks or `..`.
fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let shared = from
        .components()
        .zip(to.components())
        .take_while(|(from, to)| from == to)
        .count();
    let up = from.components().skip(shared).map(|_| Component::ParentDir);
    up.chain(to.components().skip(shared)).collect()
}

/// `text` as a TOML string.
fn toml_string(text: &str) -> String {
    let mut toml = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => toml.extend(['\\', c]),
            c if c.is_control() => toml.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => toml.push(c),
        }
    }
    toml.push('"');
    toml
}

/// Copies the engine's `isomancy-setup` into `project_dir/setup` and patches the manifest to use
/// the copy. Then checks with Cargo that the project really builds against it.
fn add_setup(project_dir: &Path) -> Result<(), String> {
    let metadata = load(project_dir)?;
    let (source, url) = default_setup(&metadata)?;
    let setup_dir = project_dir.join("setup");
    copy_dir(&source.join("src"), &setup_dir.join("src"))
        .and_then(|()| copy_setup_files(&source, &setup_dir))
        .map_err(|err| {
            format!(
                "cannot copy the setup from '{}' to '{}': {err}; check that the engine's \
                 setup has all its files, and check permissions and free space",
                source.display(),
                setup_dir.display()
            )
        })?;

    let path = project_dir.join("Cargo.toml");
    let manifest = fs::read_to_string(&path).map_err(|err| {
        format!(
            "cannot read '{}': {err}; try again in a directory that you can read and write",
            path.display()
        )
    })?;
    write_file(&path, &patch_manifest(&manifest, &url))?;

    let metadata = load(project_dir)?;
    if uses_own_setup(&metadata) {
        Ok(())
    } else {
        Err("the engine does not use the copied setup; use another engine version or path".into())
    }
}

/// `manifest` with `setup` as a workspace member, and with a patch that replaces the
/// `isomancy-setup` from the Git repository `url` with the copy in `setup`. A comment
/// explains the patch to the game's author.
fn patch_manifest(manifest: &str, url: &str) -> String {
    let manifest = manifest.replacen("[workspace]", "[workspace]\nmembers = [\"setup\"]", 1);
    format!(
        "{manifest}\n\
         # The engine is built with this game's copy of isomancy-setup in setup/, instead of\n\
         # its own. Change the values there to set up the engine for this game.\n\
         [patch.\"{url}\"]\nisomancy-setup = {{ path = \"setup\" }}\n"
    )
}

/// Copies the directory `from` to `to`, with all its contents. Creates `to` if needed.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copies the [`SETUP_FILES`] from the setup in `source` to `setup_dir`.
fn copy_setup_files(source: &Path, setup_dir: &Path) -> std::io::Result<()> {
    SETUP_FILES
        .iter()
        .try_for_each(|file| fs::copy(source.join(file), setup_dir.join(file)).map(drop))
}

/// The engine's own `isomancy-setup`: the directory of its files, and the URL of its Git
/// repository without the tag and commit, as the manifest's patch needs it.
fn default_setup(metadata: &Metadata) -> Result<(PathBuf, String), String> {
    let setup = find_package(metadata, "isomancy-setup")
        .map_err(|err| format!("{err}; use an engine version or path that has exactly one"))?;
    // For example: git+https://github.com/…/setup?tag=v0.1.1#ecc0cb0…
    let url = setup
        .source
        .as_ref()
        .and_then(|source| source.repr.strip_prefix("git+"))
        .and_then(|source| source.split(['?', '#']).next())
        .ok_or(
            "the engine's isomancy-setup does not come from Git; \
             use an engine version or path that takes it from Git",
        )?;
    let dir = setup
        .manifest_path
        .parent()
        .ok_or("cannot find the files of isomancy-setup; use another engine version or path")?;
    Ok((dir.into(), url.to_owned()))
}

/// Checks that `path` is the engine. Returns its `Cargo.toml` dependency, with the path
/// relative to `project_dir`.
fn find_engine(path: &Path, project_dir: &Path) -> Result<String, String> {
    let path = path.canonicalize().map_err(|err| {
        format!(
            "cannot open the engine path '{}': {err}; pass the engine's root directory",
            path.display()
        )
    })?;
    let manifest = path.join("Cargo.toml");
    let metadata = MetadataCommand::new()
        .manifest_path(&manifest)
        .no_deps()
        .exec()
        .map_err(|err| {
            format!(
                "cannot read '{}': {err}; check that the path is the engine's root directory, \
                 that its Cargo.toml is valid, and that Cargo is installed",
                manifest.display()
            )
        })?;
    let is_engine = metadata
        .packages
        .iter()
        .any(|package| package.name == "isomancy" && package.manifest_path == manifest);
    if !is_engine {
        return Err(format!(
            "'{}' is not the isomancy engine; pass the engine's root directory",
            path.display()
        ));
    }
    let path = relative_path(project_dir, &path);
    let path = path.to_str().ok_or_else(|| {
        format!(
            "the engine path '{}' is not valid UTF-8; move the engine to a path that is",
            path.display()
        )
    })?;
    Ok(format!("path = {}", toml_string(path)))
}

/// Checks with `git ls-remote` that the repository `url` has the tag `tag`. Returns the engine's
/// `Cargo.toml` dependency on that tag. Git never asks for credentials here.
fn check_release(url: &str, tag: &str) -> Result<String, String> {
    let output = Command::new("git")
        .args(["ls-remote", "--exit-code", "--tags", "--refs", url])
        .arg(format!("refs/tags/{tag}"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "true")
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("cannot run git: {err}; install Git, or use --engine-path"))?;
    match output.status.code() {
        Some(0) => Ok(format!("git = \"{url}\", tag = \"{tag}\"")),
        Some(2) => Err(format!("{tag} has not been released; use --engine-path")),
        _ => {
            let message = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "cannot reach {url}: {}; check the connection, or use --engine-path",
                message.trim()
            ))
        }
    }
}

/// Writes `contents` to `path`, with an error message that says how to fix a failure.
fn write_file(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents).map_err(|err| {
        format!(
            "cannot write '{}': {err}; try again in a directory that you can write to, \
             and check free space",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests;
