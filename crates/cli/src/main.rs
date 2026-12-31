use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use model::{Bug, Scenario};

mod bench;
mod hunt;
mod replay;
mod report;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Finds, shrinks and replays rare bugs in a Raft cluster.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the bugs that can be switched on
    Bugs,
    /// Search for a scenario that breaks a rule, then shrink it
    Hunt {
        /// Bug to switch on. Without it, the correct implementation is tested
        #[arg(long, value_parser = parse_bug)]
        bug: Option<Bug>,
        /// First seed to try
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Give up after this many runs
        #[arg(long, default_value_t = 100_000)]
        runs: u64,
        /// Save the shrunk scenario here
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run a saved scenario again and check that it always ends the same way
    Replay {
        file: PathBuf,
        #[arg(long, default_value_t = 100)]
        times: u32,
    },
    /// Measure how fast each bug is found and how far it shrinks
    Bench(bench::Options),
}

fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        Command::Bugs => list_bugs(),
        Command::Hunt {
            bug,
            seed,
            runs,
            out,
        } => hunt::command(bug, seed, runs, out.as_deref()),
        Command::Replay { file, times } => replay::command(&file, times),
        Command::Bench(options) => bench::command(&options),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn list_bugs() -> Result<()> {
    for bug in Bug::ALL {
        let info = bug.info();
        println!(
            "{:<20}{}\n{:20}{}\n",
            bug_id(bug),
            info.mistake,
            "",
            info.consequence
        );
    }
    Ok(())
}

/// Accepts `localRead` as well as `local-read`.
fn parse_bug(text: &str) -> std::result::Result<Bug, String> {
    let same = |bug: &Bug| kebab(text) == bug_id(*bug);
    Bug::ALL
        .into_iter()
        .find(same)
        .ok_or_else(|| "unknown bug, see `paradox bugs` for the list".into())
}

fn bug_id(bug: Bug) -> String {
    kebab(&format!("{bug:?}"))
}

fn kebab(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        if letter.is_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.extend(letter.to_lowercase());
    }
    out
}

fn load(path: &Path) -> Result<Scenario> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(serde_json::from_str(&text)?)
}

fn save(path: &Path, text: &str) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bugs_are_found_by_either_spelling() {
        for bug in Bug::ALL {
            let camel = serde_json::to_value(bug).unwrap();
            assert_eq!(parse_bug(camel.as_str().unwrap()), Ok(bug));
            assert_eq!(parse_bug(&bug_id(bug)), Ok(bug));
        }
        assert!(parse_bug("nothing").is_err());
    }
}
