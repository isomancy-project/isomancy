//! Reads a project's Cargo metadata.
//!
//! `isomancy new` checks the project it has just created with these functions, and
//! `isomancy doctor` checks an existing one. Both ask whether the project builds against its own
//! copy of `isomancy-setup`, which is what lets a game change its setup.

use std::path::Path;

use cargo_metadata::{Metadata, MetadataCommand, Package};

/// Loads the metadata of the Cargo project that contains `dir`, with all its dependencies.
///
/// Like `cargo build`, this also works from a subdirectory: Cargo searches `dir` and its parents
/// for the manifest. Fails if there is none, if a manifest is invalid, or if a dependency cannot
/// be resolved. The error contains Cargo's message.
pub fn load(dir: &Path) -> Result<Metadata, String> {
    MetadataCommand::new()
        .current_dir(dir)
        .exec()
        // Cargo's message ends with a newline, which would split the caller's advice off.
        .map_err(|err| {
            format!(
                "cannot open '{}': {}",
                dir.display(),
                err.to_string().trim_end()
            )
        })
}

/// The packages in the dependency graph that are called `name`. There is more than one if
/// several versions or sources of the package are in use.
pub fn named<'a>(metadata: &'a Metadata, name: &str) -> Vec<&'a Package> {
    metadata
        .packages
        .iter()
        .filter(|package| package.name == name)
        .collect()
}

/// Whether the project builds against its own copy of `isomancy-setup`: exactly one package of
/// that name is in use, it has no registry or Git source, and its manifest is
/// `<workspace root>/setup/Cargo.toml`.
pub fn uses_own_setup(metadata: &Metadata) -> bool {
    let expected = metadata.workspace_root.join("setup").join("Cargo.toml");
    find_package(metadata, "isomancy-setup")
        .is_ok_and(|setup| setup.source.is_none() && setup.manifest_path == expected)
}

/// Checks that the named package exists exactly once in the project dependencies. Returns a
/// reference to said package.
pub fn find_package<'a>(metadata: &'a Metadata, name: &str) -> Result<&'a Package, String> {
    match named(metadata, name).as_slice() {
        [package] => Ok(package),
        [] => Err(format!("no dependency to '{name}' found")),
        _ => Err(format!("multiple dependencies to '{name}' found")),
    }
}

#[cfg(test)]
mod tests;
