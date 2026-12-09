//! `nexus-bench` creates reproducible datasets and measures the NEXUS core (TESTING.md 6).
//!
//! Datasets are never committed; `generate` writes them below the folder the caller passes.
//! `run` starts the real core in this process against a temporary data folder.
//!
//! This is a development tool and therefore uses `std::fs` directly, like the test suites.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod generate;
mod measure;
mod report;

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "nexus-bench",
    version,
    about = "Reproducible datasets and in-process benchmarks for NEXUS FS"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Creates a dataset below a new or empty folder.
    Generate {
        /// Which dataset to create.
        #[arg(long, value_enum)]
        dataset: generate::Dataset,
        /// Seed for the reproducible layout.
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// File count for DS-FLAT (default: 50,000).
        #[arg(long)]
        files: Option<usize>,
        /// Target folder; it must be missing or empty.
        target: PathBuf,
    },
    /// Measures TESTING.md 6.3 points 1–5 against an existing dataset.
    Run {
        /// Folder created by `generate`.
        datensatz: PathBuf,
        /// Runs per target value.
        #[arg(long, default_value_t = 20)]
        runs: usize,
        /// Writes the Markdown report to this file instead of stdout.
        #[arg(long)]
        output: Option<PathBuf>,
        /// Commit shown in the report (default: `git rev-parse --short HEAD`).
        #[arg(long)]
        commit: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Generate {
            dataset,
            seed,
            files,
            target,
        } => {
            let generated = generate::generate(dataset, seed, files, &target)?;
            println!(
                "{}: {} files, {} folders, {} bytes in {}",
                dataset.label(),
                generated.files,
                generated.folders,
                generated.bytes,
                generated.root.display()
            );
        }
        Command::Run {
            datensatz,
            runs,
            output,
            commit,
        } => {
            let result = measure::run(&datensatz, runs).await?;
            let environment = report::environment(commit.as_deref());
            let markdown = report::render(&result, &environment);
            match output {
                Some(path) => {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent)
                            .with_context(|| format!("creating {}", parent.display()))?;
                    }
                    fs::write(&path, markdown)
                        .with_context(|| format!("writing {}", path.display()))?;
                    println!("wrote {}", path.display());
                }
                None => println!("{markdown}"),
            }
        }
    }
    Ok(())
}
