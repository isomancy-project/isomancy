use clap::CommandFactory;

use super::*;

#[test]
fn commands_do_not_conflict() {
    Cli::command().debug_assert();
}
