//! `isomancy update`: replaces this tool with a release of the engine.
//!
//! [`run`] reads the engine's releases from its repository, lets [`choose`] decide what to do,
//! and runs `cargo install` if a release is to be installed. It never changes a game.

use std::process::Command;

use cargo_metadata::semver::Version;

use crate::release::{fetch_versions, parse_version, ENGINE_URL};

/// What `isomancy update` does.
#[derive(Debug, PartialEq)]
enum Action {
    /// Installs this release, in place of this tool.
    Install(Version),
    /// Keeps this tool, because no release is newer.
    Keep,
}

/// Installs the release `version`, `0.2.0` or `v0.2.0`, or else the newest release, if it is
/// newer than this tool.
///
/// Fails if `version` is not a version, if the releases cannot be read, if the release does not
/// exist, or if Cargo fails. This tool stays installed when it fails.
pub fn run(version: Option<String>) -> Result<(), String> {
    let installed = Version::parse(env!("CARGO_PKG_VERSION"))
        .expect("isomancy-cli: invalid cargo package version");
    let requested = version.as_deref().map(parse_version).transpose()?;
    let releases = fetch_versions(ENGINE_URL)?;
    let action = choose(requested.as_ref(), &installed, &releases)?;
    install(action)
}

/// Decides what to do with this tool, at the version `installed`, given the `released`
/// versions. A `requested` version is installed even if it is older. Without one, the newest
/// release is installed if it is newer.
///
/// Fails if `requested` was not released, or if there are no releases.
fn choose(
    requested: Option<&Version>,
    installed: &Version,
    released: &[Version],
) -> Result<Action, String> {
    let latest = released
        .iter()
        .max()
        .ok_or_else(|| "no releases found".to_string())?;
    let version = requested.unwrap_or(latest);
    if !released.contains(version) {
        return Err(format!(
            "version v{version} not released; choose another version"
        ));
    }
    if requested.is_none() && version <= installed {
        Ok(Action::Keep)
    } else {
        Ok(Action::Install(version.to_owned()))
    }
}

/// The `cargo install` command that replaces this tool with the release `version`.
fn install_command(version: &Version) -> Command {
    let mut command = Command::new("cargo");
    command.args([
        "install",
        "--locked",
        "--git",
        ENGINE_URL,
        "--tag",
        &format!("v{version}"),
        "isomancy-cli",
    ]);
    command
}

/// Carries out `action`. Installing runs `cargo install` with the release's tag.
fn install(action: Action) -> Result<(), String> {
    /// Installs the release `version` with Cargo.
    fn run_install_command(version: &Version) -> Result<(), String> {
        let status = install_command(version)
            .status()
            .map_err(|err| format!("failed to start cargo install: {err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("cargo install failed ({status})"))
        }
    }

    /// Tells the user that this tool is the newest release.
    fn up_to_date() -> Result<(), String> {
        println!(
            "isomancy-cli {} is already up-to-date",
            env!("CARGO_PKG_VERSION")
        );
        Ok(())
    }

    match action {
        Action::Keep => up_to_date(),
        Action::Install(version) => run_install_command(&version),
    }
}

#[cfg(test)]
mod tests;
