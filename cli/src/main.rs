//! The `isomancy` command line tool. It creates Isomancy projects.
//!
//! Run `isomancy --help` for the available commands.

use cargo_metadata::{MetadataCommand, Package};
use clap::{Parser, Subcommand};
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const CARGO_TEMPLATE: &str = include_str!("templates/Cargo.toml.template");
const MAIN_TEMPLATE: &str = include_str!("templates/src/main.rs.template");
const SETUP_FILES: [&str; 4] = ["Cargo.toml", "clippy.toml", "LICENSE-MIT", "LICENSE-APACHE"];

#[derive(Parser)]
#[command(name = "isomancy")]
#[command(about = "Creates Isomancy projects")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Creates a new project in the current directory
    New {
        /// Name of the new project
        name: String,
        /// Path of a local engine, used instead of the released one
        #[arg(long, short)]
        engine_path: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Commands::New { name, engine_path } => env::current_dir()
            .map_err(|err| {
                format!(
                    "cannot open the current directory: {err}; \
                 change to a directory that exists and that you can open"
                )
            })
            .and_then(|dir| create_project(&dir, &name, engine_path.as_deref())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Creates the project `name` in `parent`. `engine_path` is relative to `parent`.
fn create_project(parent: &Path, name: &str, engine_path: Option<&Path>) -> Result<(), String> {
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
    add_setup(&project_dir)?;
    cleanup.0 = None;

    println!("Created '{name}'. Run the game:");
    println!("cd {name}");
    println!("cargo run");
    Ok(())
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

fn already_exists(dir: &Path) -> String {
    format!(
        "'{}' already exists; use another name, or delete it first",
        dir.display()
    )
}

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

fn is_inside_cargo_project(dir: &Path) -> bool {
    dir.ancestors().any(|dir| dir.join("Cargo.toml").exists())
}

fn add_setup(project_dir: &Path) -> Result<(), String> {
    let (source, url) = default_setup(project_dir)?;
    let setup_dir = project_dir.join("setup");
    copy_dir(&source.join("src"), &setup_dir.join("src"))
        .and_then(|()| {
            SETUP_FILES
                .iter()
                .try_for_each(|file| fs::copy(source.join(file), setup_dir.join(file)).map(drop))
        })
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

    if !uses_own_setup(project_dir)? {
        return Err(
            "the engine does not use the copied setup; use another engine version or path".into(),
        );
    }
    Ok(())
}

fn patch_manifest(manifest: &str, url: &str) -> String {
    let manifest = manifest.replacen("[workspace]", "[workspace]\nmembers = [\"setup\"]", 1);
    format!("{manifest}\n[patch.\"{url}\"]\nisomancy-setup = {{ path = \"setup\" }}\n")
}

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

fn find_setup(project_dir: &Path) -> Result<Package, String> {
    let metadata = MetadataCommand::new()
        .manifest_path(project_dir.join("Cargo.toml"))
        .exec()
        .map_err(|err| {
            format!(
                "cannot read the dependencies of the new game: {err}; check the connection, \
                 and use another engine version or path if the error is about the engine"
            )
        })?;
    let mut setups = metadata
        .packages
        .into_iter()
        .filter(|package| package.name == "isomancy-setup");
    match (setups.next(), setups.next()) {
        (Some(setup), None) => Ok(setup),
        (None, _) => Err(
            "the engine does not depend on isomancy-setup; use an engine version or path that does"
                .into(),
        ),
        _ => Err(
            "the engine uses more than one isomancy-setup; use another engine version or path"
                .into(),
        ),
    }
}

fn default_setup(project_dir: &Path) -> Result<(PathBuf, String), String> {
    let setup = find_setup(project_dir)?;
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

fn uses_own_setup(project_dir: &Path) -> Result<bool, String> {
    let manifest = project_dir
        .join("setup/Cargo.toml")
        .canonicalize()
        .map_err(|err| {
            format!("cannot open the copied setup: {err}; use another engine version or path")
        })?;
    let setup = find_setup(project_dir)?;
    Ok(setup.source.is_none() && setup.manifest_path == manifest)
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
