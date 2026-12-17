//! `nexus-bench` creates reproducible datasets and measures the NEXUS core (TESTING.md 6).
//!
//! Datasets are never committed; `generate` writes them below the folder the caller passes.
//! `run` starts the real core in this process against a temporary data folder.
//!
//! This is a development tool and therefore uses `std::fs` directly, like the test suites.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod generate;
mod mcp;
mod measure;
mod phases;
mod report;

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use phases::PhaseRecorder;
use tracing_subscriber::layer::SubscriberExt;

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
    /// Measures renaming and moving with the phase spans of the core (BUG-005).
    Operations {
        /// Folder created by `generate`.
        datensatz: PathBuf,
        /// Runs per value.
        #[arg(long, default_value_t = 20)]
        runs: usize,
        /// Files per rename batch and per move call.
        #[arg(long, default_value_t = 100)]
        batch: usize,
        /// Writes the Markdown report to this file instead of stdout.
        #[arg(long)]
        output: Option<PathBuf>,
        /// Commit shown in the report (default: `git rev-parse --short HEAD`).
        #[arg(long)]
        commit: Option<String>,
    },
    /// Measures MCP tool latency (nexus-mcp to nexusd) and the pipe roundtrip (S6-10).
    Mcp {
        /// Folder created by `generate`; the benchmark adds `mcp-4kib.txt` to its root.
        datensatz: PathBuf,
        /// Runs per measured call.
        #[arg(long, default_value_t = 20)]
        runs: usize,
        /// Path to `nexusd.exe` (default: next to `nexus-bench.exe`).
        #[arg(long)]
        nexusd: Option<PathBuf>,
        /// Path to `nexus-mcp.exe` (default: next to `nexus-bench.exe`).
        #[arg(long)]
        nexus_mcp: Option<PathBuf>,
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
            write_or_print(output, markdown)?;
        }
        Command::Operations {
            datensatz,
            runs,
            batch,
            output,
            commit,
        } => {
            // The recorder must be global: the spans of the core are created on every worker
            // thread of the async runtime, not only on the thread that started the run.
            let recorder = PhaseRecorder::default();
            tracing::subscriber::set_global_default(
                tracing_subscriber::registry().with(recorder.clone()),
            )
            .ok();
            let result =
                measure::run_operations(&datensatz, runs, batch, || recorder.samples()).await?;
            let environment = report::environment(commit.as_deref());
            let markdown = report::render_operations(&result, &environment);
            write_or_print(output, markdown)?;
        }
        Command::Mcp {
            datensatz,
            runs,
            nexusd,
            nexus_mcp,
            output,
            commit,
        } => {
            let result =
                mcp::run(&datensatz, runs, nexusd.as_deref(), nexus_mcp.as_deref()).await?;
            let environment = report::environment(commit.as_deref());
            let markdown = report::render_mcp(&result, &environment);
            write_or_print(output, markdown)?;
        }
    }
    Ok(())
}

fn write_or_print(output: Option<PathBuf>, markdown: String) -> Result<()> {
    match output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            fs::write(&path, markdown).with_context(|| format!("writing {}", path.display()))?;
            println!("wrote {}", path.display());
        }
        None => println!("{markdown}"),
    }
    Ok(())
}
