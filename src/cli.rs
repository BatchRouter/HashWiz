use std::io::{self, BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde::Serialize;

use crate::files::Algorithm;
use crate::{duplicates, files, manifest, work::Work};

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
    /// Open the desktop app.
    #[cfg(feature = "desktop")]
    Desktop,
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

/// JSON leaves DEL and the C1 controls as they are, and a terminal can act on them. The escaped
/// form decodes to the same text.
fn json_text(value: &impl Serialize) -> serde_json::Result<String> {
    let text = serde_json::to_string(value)?;
    if !text.contains(char::is_control) {
        return Ok(text);
    }
    let mut escaped = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        if ch.is_control() {
            escaped.push_str(&format!("\\u{:04x}", ch as u32));
        } else {
            escaped.push(ch);
        }
    }
    Ok(escaped)
}

fn json_report(out: &mut impl Write, report: &impl Serialize) -> Result<()> {
    writeln!(out, "{}", json_text(report)?)?;
    Ok(())
}

fn readable_path(path: &str) -> String {
    if path.chars().any(char::is_control) {
        return format!("{path:?}");
    }
    path.to_owned()
}

/// Error messages can quote names from a manifest, so escape their control characters.
fn diagnostic(error: &anyhow::Error) -> String {
    escape(&format!("{error:#}"))
}

fn escape(message: &str) -> String {
    let mut text = String::new();
    for ch in message.chars() {
        if ch.is_control() {
            text.extend(ch.escape_default());
        } else {
            text.push(ch);
        }
    }
    text
}

/// Says on stderr what the results leave out. True when they are complete.
fn complete(out: &mut impl Write, skipped: &[files::Skipped]) -> Result<bool> {
    if skipped.is_empty() {
        return Ok(true);
    }
    out.flush()?;
    for skip in skipped {
        eprintln!(
            "Skipped {}: {}",
            readable_path(&skip.path),
            escape(&skip.reason)
        );
    }
    eprintln!(
        "Results are incomplete. Files and folders skipped: {}.",
        skipped.len()
    );
    Ok(false)
}

fn run(cli: Cli, out: &mut impl Write) -> Result<bool> {
    let jobs = cli.jobs.map_or_else(files::default_jobs, NonZeroUsize::get);
    let work = Work::default();
    let algorithm = cli.algorithm.unwrap_or(Algorithm::Blake3);
    match cli.command {
        #[cfg(feature = "desktop")]
        Command::Desktop => unreachable!("desktop is launched before stdout is locked"),
        Command::Hash { paths } => {
            let report = files::hash_paths(&paths, jobs, algorithm, &work)?;
            if cli.json {
                json_report(out, &report)?;
            } else {
                for file in report.files {
                    writeln!(out, "{}  {}", file.digest, readable_path(&file.path))?;
                }
            }
            return complete(out, &report.skipped);
        }
        Command::Create { path, output } => {
            let report = manifest::create(&path, &output, jobs, algorithm, &work)?;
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
            let report = manifest::check(&manifest, root.as_deref(), jobs, cli.algorithm, &work)?;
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
            let report = duplicates::find(&paths, algorithm, jobs, &work)?;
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
            return complete(out, &report.skipped);
        }
    }
    Ok(true)
}

pub fn main(binary: &'static str) -> ExitCode {
    use clap::{CommandFactory, FromArgMatches};
    #[cfg(feature = "desktop")]
    if desktop_alias_without_args() {
        return launch_desktop(binary);
    }
    let cli = Cli::from_arg_matches(&Cli::command().name(binary).bin_name(binary).get_matches())
        .unwrap_or_else(|error| error.exit());
    #[cfg(feature = "desktop")]
    if matches!(cli.command, Command::Desktop) {
        return launch_desktop(binary);
    }
    let stdout = io::stdout();
    let mut output = BufWriter::new(stdout.lock());
    match run(cli, &mut output).and_then(|ok| {
        output.flush()?;
        Ok(ok)
    }) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{binary}: {}", diagnostic(&error));
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "desktop")]
fn desktop_alias_without_args() -> bool {
    let mut args = std::env::args_os();
    args.next()
        .is_some_and(|arg| is_desktop_alias(std::path::Path::new(&arg)))
        && args.next().is_none()
}

#[cfg(feature = "desktop")]
fn is_desktop_alias(executable: &std::path::Path) -> bool {
    executable
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("hashwiz-desktop")
                || name.eq_ignore_ascii_case("hashwiz-desktop.exe")
        })
}

#[cfg(feature = "desktop")]
fn launch_desktop(binary: &str) -> ExitCode {
    match crate::desktop::launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{binary}: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn only_the_offline_desktop_alias_routes_without_arguments() {
        for name in ["hashwiz-desktop", "folder/HASHWIZ-DESKTOP.EXE"] {
            assert!(is_desktop_alias(Path::new(name)), "{name}");
        }
        for name in [
            "hwz",
            "hashwiz.exe",
            "hwz-desktop",
            "hashwiz-desktop.cmd",
            "hashwiz-desktop.exe.bak",
        ] {
            assert!(!is_desktop_alias(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn json_escapes_the_controls_a_terminal_acts_on() {
        let name = "a\u{9b}31m\u{7f}\u{1b}é";
        let text = super::json_text(&name).unwrap();
        assert_eq!(text, r#""a\u009b31m\u007f\u001bé""#);
        assert_eq!(serde_json::from_str::<String>(&text).unwrap(), name);
    }
}
