//! `isomancy doctor`: checks that a game and the tools it needs are in order.
//!
//! First, [`run`] finds the game: the Cargo project around the directory, and the `isomancy`
//! package that it depends on. If there is no game, it stops with an error. Then it runs each
//! of the [`CHECKS`], which looks at the [`Game`] and returns a [`Status`], and prints it.

use std::{
    fmt::Display,
    path::Path,
    process::{Command, Output},
};

use cargo_metadata::{semver::Version, Metadata, Package};

use crate::project::{find_package, load, named, uses_own_setup};

/// The advice for a directory that is not inside a game.
const NOT_A_GAME: &str = "run doctor inside a game, or create one with 'isomancy new <name>'";

/// The checks, in the order they run and are printed.
const CHECKS: [Check; 4] = [
    Check {
        name: "cli version",
        description: "Compares this tool's version with the game's engine. An older tool may \
                      not know how the engine sets up a game, so update it first.",
        run: check_cli,
    },
    Check {
        name: "rustc version",
        description: "Checks that the game's Rust compiler is at least the version that the \
                      engine needs (its rust-version).",
        run: check_rust,
    },
    Check {
        name: "isomancy-math",
        description: "Checks that the game uses one copy of isomancy-math. Each copy has its \
                      own types, so values from one do not fit the engine's other copy.",
        run: check_math,
    },
    Check {
        name: "isomancy-setup",
        description: "Checks that the game builds against its own copy of isomancy-setup, in \
                      setup/. The game's Cargo.toml patches it in, in place of the engine's.",
        run: check_setup,
    },
];

/// The result of a check.
#[derive(Debug, PartialEq)]
pub enum Status {
    /// Everything is in order.
    Pass,
    /// In order, with something worth knowing, such as the versions that were compared.
    Info(String),
    /// A problem. The message says what is wrong and how to fix it.
    Fail(String),
}

impl Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Status::Pass => write!(f, "pass"),
            Status::Info(msg) => write!(f, "info: {msg}"),
            Status::Fail(msg) => write!(f, "fail: {msg}"),
        }
    }
}

/// The game that the checks look at.
pub struct Game<'a> {
    /// The directory that doctor runs in. Tools run here too, so that they see the game's
    /// settings, such as its `rust-toolchain.toml`.
    dir: &'a Path,
    metadata: &'a Metadata,
    /// The engine that the game depends on.
    isomancy: &'a Package,
}

/// One check of `isomancy doctor`.
struct Check {
    /// A short name, printed as `check <name>`.
    name: &'static str,
    /// What the check checks, and why. Printed when it fails.
    description: &'static str,
    run: fn(&Game) -> Status,
}

/// Checks the game that contains `dir` and prints the result of each check.
///
/// Fails if `dir` is not inside a game, if Cargo cannot read the game's metadata, or if a check
/// fails.
pub fn run(dir: &Path) -> Result<(), String> {
    let metadata = load(dir).map_err(|err| format!("{err}; {NOT_A_GAME}"))?;
    let game = Game {
        dir,
        metadata: &metadata,
        isomancy: find_isomancy(&metadata)?,
    };

    println!("Checking the game in '{}'", game.metadata.workspace_root);
    println!();
    let mut failed = false;
    for check in &CHECKS {
        let status = (check.run)(&game);
        if let Status::Fail(_) = status {
            failed = true;
            println!(
                "* check {}\n{}\n => {status}\n",
                check.name, check.description
            );
        } else {
            println!("* check {} => {status}", check.name);
        }
    }

    if failed {
        Err("isomancy doctor has found problems that require your attention".into())
    } else {
        Ok(())
    }
}

/// The `isomancy` package that the game in `metadata` depends on. Fails if the project does
/// not depend on exactly one, or if it is the engine itself.
fn find_isomancy(metadata: &Metadata) -> Result<&Package, String> {
    let isomancy = match named(metadata, "isomancy").as_slice() {
        [isomancy] => *isomancy,
        [] => return Err(format!("this project does not use isomancy; {NOT_A_GAME}")),
        _ => {
            return Err(
                "the game uses more than one isomancy; depend on one engine version, \
                 in the game's Cargo.toml"
                    .into(),
            )
        }
    };
    if metadata.workspace_members.contains(&isomancy.id) {
        return Err(format!("this is the engine, not a game; {NOT_A_GAME}"));
    }
    Ok(isomancy)
}

/// Fails if this tool is older than the game's engine. A newer tool is only reported.
fn check_cli(game: &Game) -> Status {
    let engine = &game.isomancy.version;
    let cli = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo checks package versions");
    let message = format!(
        "isomancy {cli} is older than the game's engine {engine}; update isomancy, \
         then run doctor again"
    );
    check_version(engine, &cli, message)
}

/// Fails if the game's `rustc` is older than the engine's `rust-version`, or does not run.
fn check_rust(game: &Game) -> Status {
    let Some(minimum) = &game.isomancy.rust_version else {
        return Status::Fail(
            "the engine sets no rust-version; use an engine version that does".into(),
        );
    };
    let output = match Command::new("rustc")
        .arg("--version")
        .current_dir(game.dir)
        .output()
    {
        Ok(output) => output,
        Err(err) => {
            return Status::Fail(format!(
                "cannot run rustc: {err}; install Rust from https://rustup.rs"
            ))
        }
    };
    match rustc_version(&output) {
        Ok(version) => check_version(
            minimum,
            &version,
            format!(
                "Rust {version} is older than {minimum}, which the engine needs; update Rust, \
                 for example with 'rustup update'"
            ),
        ),
        Err(err) => Status::Fail(format!(
            "{err}; check the game's Rust toolchain, or install Rust from https://rustup.rs"
        )),
    }
}

/// Fails unless the game uses exactly one `isomancy-math`.
fn check_math(game: &Game) -> Status {
    match find_package(game.metadata, "isomancy-math") {
        Ok(_) => Status::Pass,
        Err(err) => Status::Fail(format!(
            "{err}; let the game take isomancy-math through the engine, as isomancy::math, \
             or depend on it with the same URL and tag as the engine"
        )),
    }
}

/// Fails if the game does not build against its own `isomancy-setup`. See
/// [`uses_own_setup`].
fn check_setup(game: &Game) -> Status {
    if uses_own_setup(game.metadata) {
        Status::Pass
    } else {
        Status::Fail(
            "the game does not build against its own isomancy-setup; check that setup/ exists, \
             and that the [patch] in the game's Cargo.toml names the URL of the engine's setup"
                .into(),
        )
    }
}

/// Reports `actual` and `min` if `actual` is at least `min`, else fails with `message`.
/// A pre-release comes before its release, so `1.97.0-nightly` is older than `1.97.0`.
fn check_version(min: &Version, actual: &Version, message: String) -> Status {
    if min <= actual {
        Status::Info(format!("{actual} >= {min}"))
    } else {
        Status::Fail(message)
    }
}

/// The version in the output of `rustc --version`, such as `rustc 1.97.0 (abc 2026-01-01)`.
fn rustc_version(output: &Output) -> Result<Version, String> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("rustc failed: {}", stderr.trim()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .split_whitespace()
        .nth(1)
        .and_then(|version| Version::parse(version).ok())
        .ok_or_else(|| format!("cannot read the version in '{}'", stdout.trim()))
}

#[cfg(test)]
mod tests;
