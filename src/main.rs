mod duplicates;
mod files;
mod manifest;

use std::io::{self, BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde::Serialize;

use files::{Algorithm, Record};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Emit one JSON report on stdout.
    #[arg(long, global = true)]
    json: bool,

    /// Digest for new results (default: blake3). Check uses the manifest's algorithm.
    #[arg(short, long, global = true, value_enum)]
    algorithm: Option<Algorithm>,

    /// Maximum worker threads (default: available logical CPUs, capped at 8).
    #[arg(short, long, global = true)]
    jobs: Option<NonZeroUsize>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Hash files and all regular files under directory paths.
    Hash {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Write a new JSON manifest for a file or directory.
    Create {
        path: PathBuf,
        /// New file to create. An existing file is never overwritten.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Verify the files listed in a manifest.
    Check {
        manifest: PathBuf,
        /// Directory containing the listed paths (default: the manifest's parent).
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Find exactly matching files and calculate their logical reclaimable bytes.
    Duplicates {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
}

#[derive(Serialize)]
struct HashReport {
    algorithm: Algorithm,
    files: Vec<Record>,
}

fn json_report(out: &mut impl Write, report: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *out, report)?;
    writeln!(out)?;
    Ok(())
}

fn readable_path(path: &str) -> String {
    if path.chars().any(char::is_control) {
        return format!("{path:?}");
    }
    path.to_owned()
}

fn run(cli: Cli, out: &mut impl Write) -> Result<bool> {
    let jobs = cli.jobs.map_or_else(
        || std::thread::available_parallelism().map_or(1, |count| count.get().min(8)),
        NonZeroUsize::get,
    );
    let algorithm = cli.algorithm.unwrap_or(Algorithm::Blake3);
    match cli.command {
        Command::Hash { paths } => {
            let entries = files::scan(&paths)?;
            let files = files::map_parallel(&entries, jobs, |entry| {
                files::hash_record(entry, files::display_path(&entry.path)?, algorithm)
            })?;
            if cli.json {
                json_report(out, &HashReport { algorithm, files })?;
            } else {
                for file in files {
                    writeln!(out, "{}  {}", file.digest, readable_path(&file.path))?;
                }
            }
        }
        Command::Create { path, output } => {
            let report = manifest::create(&path, &output, jobs, algorithm)?;
            if cli.json {
                json_report(out, &report)?;
            } else {
                writeln!(
                    out,
                    "Wrote {} {} checksums to {}.",
                    report.files_written,
                    report.algorithm,
                    readable_path(&report.manifest)
                )?;
            }
        }
        Command::Check { manifest, root } => {
            let report = manifest::check(&manifest, root.as_deref(), jobs, cli.algorithm)?;
            if cli.json {
                json_report(out, &report)?;
            } else {
                for file in &report.files {
                    write!(out, "{}  {}", file.status, readable_path(&file.path))?;
                    if let Some(detail) = &file.detail {
                        write!(out, " ({detail})")?;
                    }
                    writeln!(out)?;
                }
                writeln!(
                    out,
                    "Checked {} files using {}.",
                    report.files.len(),
                    report.algorithm
                )?;
            }
            return Ok(report.ok);
        }
        Command::Duplicates { paths } => {
            let report = duplicates::find(&paths, algorithm, jobs)?;
            if cli.json {
                json_report(out, &report)?;
            } else {
                for group in &report.groups {
                    writeln!(
                        out,
                        "{} bytes each, {} reclaimable, {} {}",
                        group.size, group.reclaimable_bytes, report.algorithm, group.digest
                    )?;
                    for path in &group.paths {
                        writeln!(out, "  {}", readable_path(path))?;
                    }
                }
                writeln!(
                    out,
                    "Scanned {} paths. {} groups, {} logical bytes reclaimable.",
                    report.files_scanned,
                    report.groups.len(),
                    report.reclaimable_bytes
                )?;
            }
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let stdout = io::stdout();
    let mut output = BufWriter::new(stdout.lock());
    match run(cli, &mut output).and_then(|ok| {
        output.flush()?;
        Ok(ok)
    }) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("hashwiz: {error:#}");
            ExitCode::FAILURE
        }
    }
}
