//! Tests for `isomancy update`. They never install anything; Task 10 tests a real install.

use super::*;

fn v(minor: u64) -> Version {
    Version::new(0, minor, 0)
}

/// The releases that most tests use: 0.8.0, 0.9.0 and 0.10.0, in no particular order.
fn released() -> Vec<Version> {
    vec![v(8), v(10), v(9)]
}

#[test]
fn the_newest_release_is_the_default() {
    assert_eq!(Ok(Action::Install(v(10))), choose(None, &v(9), &released()));
}

#[test]
fn newer_installations_are_kept() {
    assert_eq!(Ok(Action::Keep), choose(None, &v(10), &released()));
    assert_eq!(Ok(Action::Keep), choose(None, &v(11), &released()));
}

/// Versions compare as numbers, so 0.10.0 is the newest, whatever the order of the tags.
#[test]
fn the_order_of_the_releases_does_not_matter() {
    assert_eq!(
        Ok(Action::Install(v(10))),
        choose(None, &v(8), &[v(10), v(9)])
    );
}

#[test]
fn older_releases_can_be_requested() {
    assert_eq!(
        Ok(Action::Install(v(9))),
        choose(Some(&v(9)), &v(10), &released())
    );
}

#[test]
fn unknown_releases_are_errors() {
    let err = choose(Some(&v(7)), &v(9), &released()).unwrap_err();
    assert!(err.contains("v0.7.0"), "{err}");
}

#[test]
fn there_must_be_a_release() {
    assert!(choose(None, &v(9), &[]).is_err());
}

#[test]
fn cargo_installs_the_release() {
    let command = install_command(&v(10));
    let args: Vec<_> = command.get_args().collect();
    assert_eq!("cargo", command.get_program());
    assert_eq!(
        [
            "install",
            "--locked",
            "--git",
            "https://github.com/isomancy-project/isomancy",
            "--tag",
            "v0.10.0",
            "isomancy-cli",
        ],
        args.as_slice()
    );
}
