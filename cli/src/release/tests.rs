//! Tests for reading the engine's releases. They run offline, on local repositories.

use std::{path::Path, process::Command};

use super::*;

/// Runs `git` in `dir` without the user's settings. Fails the test if Git fails.
fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?} failed:\n{stderr}");
}

#[test]
fn versions_can_start_with_v() {
    assert_eq!(Version::new(0, 2, 0), parse_version("0.2.0").unwrap());
    assert_eq!(Version::new(0, 2, 0), parse_version("v0.2.0").unwrap());
}

#[test]
fn other_text_is_not_a_version() {
    for text in ["latest", "", "v", "0.2"] {
        let err = parse_version(text).unwrap_err();
        assert!(err.contains(&format!("'{text}'")), "{err}");
    }
}

/// Pre-releases and other tags are ignored, and `v0.10.0` is newer than `v0.9.0`.
#[test]
fn only_release_tags_are_versions() {
    let output = "a\trefs/tags/Milestone-4\nb\trefs/tags/v0.9.0\n\
                  c\trefs/tags/v0.10.0\nd\trefs/tags/v1.0.0-rc.1\n";
    let versions = process_versions(output);
    assert_eq!(
        vec![Version::new(0, 9, 0), Version::new(0, 10, 0)],
        versions
    );
    assert_eq!(Some(&Version::new(0, 10, 0)), versions.iter().max());
}

#[test]
fn a_repository_without_releases_has_no_versions() {
    assert!(process_versions("").is_empty());
}

#[test]
fn the_release_tags_of_a_repository_are_read() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    git(
        dir.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "start"],
    );
    for tag in ["v0.9.0", "v0.10.0", "Milestone-4"] {
        git(dir.path(), &["tag", tag]);
    }

    let mut versions = fetch_versions(&format!("file://{}", dir.path().display())).unwrap();
    versions.sort();
    assert_eq!(
        vec![Version::new(0, 9, 0), Version::new(0, 10, 0)],
        versions
    );
}

#[test]
fn an_unreachable_repository_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("file://{}/missing", dir.path().display());
    let err = fetch_versions(&url).unwrap_err();
    assert!(err.contains(&format!("{}", dir.path().display())), "{err}");
}

#[test]
fn tool_version_is_the_package_version() {
    assert_eq!(tool_version().to_string(), env!("CARGO_PKG_VERSION"));
}
