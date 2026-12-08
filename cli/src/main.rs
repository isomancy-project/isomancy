//! The `isomancy` command line tool. It creates and checks Isomancy games.
//!
//! Run `isomancy --help` for the available commands.

mod doctor;
mod new;
mod project;
mod release;
mod update;

use clap::{Parser, Subcommand};
use std::{env, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(name = "isomancy")]
#[command(about = "Creates and checks Isomancy games")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Creates a new project in a new directory, inside the current one
    New {
        /// Name of the new project, and of its directory
        name: String,
        /// Path of a local engine, used instead of the released one
        #[arg(long, short)]
        engine_path: Option<PathBuf>,
    },
    /// Makes the current directory a new project, named after the directory
    Init {
        /// Path of a local engine, used instead of the released one
        #[arg(long, short)]
        engine_path: Option<PathBuf>,
    },
    /// Checks the game in the current directory, and the tools it needs
    Doctor,
    /// Replaces this tool with the given release, or the newest one
    Update {
        /// The version to update to, latest by default
        version: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = env::current_dir().map_err(|err| {
        format!(
            "cannot open the current directory: {err}; \
             change to a directory that exists and that you can open"
        )
    });
    let result = cwd.and_then(|dir| match cli.command {
        Commands::New { name, engine_path } => new::run(&dir, &name, engine_path.as_deref()),
        Commands::Init { engine_path } => new::init(&dir, engine_path.as_deref()),
        Commands::Doctor => doctor::run(&dir),
        Commands::Update { version } => update::run(version),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
