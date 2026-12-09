//! The engine's releases: the `vX.Y.Z` tags in its repository.
//!
//! [`fetch_versions`] reads the tags with `git ls-remote`. Other tags, such as `Milestone-4`,
//! and pre-releases are ignored.

use std::process::Command;

use cargo_metadata::semver::Version;

/// The engine's repository, from the workspace's `repository` in `Cargo.toml`.
pub const ENGINE_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// This tool's version, from its `Cargo.toml`.
///
/// # Panics
///
/// Never: Cargo refuses to build a package whose version is not valid.
pub fn tool_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo checks package versions")
}

/// The version in `version`, such as `0.2.0` or `v0.2.0`.
pub fn parse_version(version: &str) -> Result<Version, String> {
    Version::parse(version.strip_prefix("v").unwrap_or(version))
        .map_err(|err| format!("invalid version string '{version}': {err}"))
}

/// The repo's releases: the versions of its `vX.Y.Z` tags, read with `git ls-remote`.
pub fn fetch_versions(url: &str) -> Result<Vec<Version>, String> {
    let args = ["ls-remote", "--refs", "--tags", url, r"v*"];
    let output = Command::new("git").args(args).output().map_err(|err| {
        format!("failed to start git ls-remote: {err}; make sure git is installed and on path")
    })?;
    if output.status.success() {
        Ok(process_versions(&String::from_utf8_lossy(&output.stdout)))
    } else {
        Err(format!(
            "git ls-remote failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// The version in one line of `git ls-remote` output, such as
/// `<hash>\trefs/tags/v0.2.0`. `None` if the line is not a release tag.
fn extract_version(line: &str) -> Option<Version> {
    let (_sha, ref_path) = line.split_once('\t')?;
    ref_path
        .trim()
        .strip_prefix("refs/tags/v")
        .and_then(|version| Version::parse(version).ok())
        .filter(|version| version.pre.is_empty())
}

/// The versions of the release tags in the output of `git ls-remote`, in its order.
fn process_versions(s: &str) -> Vec<Version> {
    s.lines().filter_map(extract_version).collect()
}

#[cfg(test)]
mod tests;
