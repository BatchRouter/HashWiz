use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::files::{self, Algorithm, DigestBytes, Record, ScannedFile};

const VERSION: u32 = 1;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    algorithm: Algorithm,
    files: Vec<Record>,
}

#[derive(Serialize)]
pub struct CreateReport {
    pub algorithm: Algorithm,
    pub manifest: String,
    pub files_written: usize,
}

#[derive(Serialize)]
pub struct CheckReport {
    pub algorithm: Algorithm,
    pub ok: bool,
    pub files: Vec<FileCheck>,
}

#[derive(Serialize)]
pub struct FileCheck {
    pub path: String,
    pub status: CheckStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Missing,
    SizeMismatch,
    DigestMismatch,
    Error,
}

impl std::fmt::Display for CheckStatus {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::SizeMismatch => "size mismatch",
            Self::DigestMismatch => "digest mismatch",
            Self::Error => "error",
        })
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn portable_component(component: &str) -> bool {
    if component.is_empty()
        || component.ends_with(['.', ' '])
        || component.chars().any(|character| {
            character.is_ascii_control()
                || matches!(character, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*')
        })
    {
        return false;
    }
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    for prefix in ["COM", "LPT"] {
        if matches!(
            stem.strip_prefix(prefix),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        ) {
            return false;
        }
    }
    true
}

fn validate_path(path: &str) -> Result<()> {
    ensure!(
        path.split('/').all(portable_component),
        "invalid portable manifest path {path:?}"
    );
    Ok(())
}

fn register_path<'a>(seen: &mut BTreeSet<&'a str>, path: &'a str) -> Result<()> {
    validate_path(path)?;
    ensure!(seen.insert(path), "duplicate manifest path {path:?}");
    Ok(())
}

pub fn create(
    input: &Path,
    output: &Path,
    jobs: usize,
    algorithm: Algorithm,
) -> Result<CreateReport> {
    let output_display = files::display_path(output)?;
    match fs::symlink_metadata(output) {
        Ok(_) => bail!("manifest already exists: {output:?}"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("inspect manifest path {output:?}"));
        }
    }

    let input: PathBuf = input.components().collect();
    let files = files::scan(std::slice::from_ref(&input))?;
    let base = if input.is_dir() {
        &input
    } else {
        input.parent().context("find manifest input parent")?
    };
    let records = files::map_parallel(&files, jobs, |entry| {
        let relative = entry.path.strip_prefix(base)?;
        let parts = relative
            .iter()
            .map(|part| part.to_str().context("manifest path is not valid UTF-8"))
            .collect::<Result<Vec<_>>>()?;
        let path = parts.join("/");
        validate_path(&path)?;
        files::hash_record(entry, path, algorithm)
    })?;
    let manifest = Manifest {
        version: VERSION,
        algorithm,
        files: records,
    };
    let mut temporary = tempfile::NamedTempFile::new_in(parent(output))
        .with_context(|| format!("create temporary manifest for {output:?}"))?;
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        serde_json::to_writer_pretty(&mut writer, &manifest)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary
        .persist_noclobber(output)
        .with_context(|| format!("save new manifest {output:?}"))?;
    Ok(CreateReport {
        algorithm,
        manifest: output_display,
        files_written: manifest.files.len(),
    })
}

fn inspect_under(root: &Path, relative: &str) -> Result<Option<(PathBuf, Metadata)>> {
    let mut path = root.to_path_buf();
    let mut components = relative.split('/').peekable();
    while let Some(component) = components.next() {
        path.push(component);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).with_context(|| format!("inspect {path:?}")),
        };
        let last = components.peek().is_none();
        ensure!(
            files::supported(&metadata),
            "unsupported file or link: {path:?}"
        );
        if last {
            ensure!(metadata.is_file(), "expected a regular file at {path:?}");
            return Ok(Some((path, metadata)));
        }
        ensure!(metadata.is_dir(), "expected a directory at {path:?}");
    }
    unreachable!("validated manifest paths contain at least one component")
}

fn check_file(
    root: &Path,
    record: &Record,
    expected: DigestBytes,
    algorithm: Algorithm,
) -> Result<(CheckStatus, Option<String>)> {
    let Some((path, metadata)) = inspect_under(root, &record.path)? else {
        return Ok((CheckStatus::Missing, None));
    };
    let size = metadata.len();
    if size != record.size {
        return Ok((
            CheckStatus::SizeMismatch,
            Some(format!("expected {} bytes, found {size}", record.size)),
        ));
    }
    let hashed = files::hash(&ScannedFile { path, size }, algorithm, false)?;
    if hashed.digest != expected {
        return Ok((
            CheckStatus::DigestMismatch,
            Some(format!(
                "expected {}, found {}",
                record.digest,
                hex::encode(hashed.digest)
            )),
        ));
    }
    Ok((CheckStatus::Ok, None))
}

pub fn check(
    path: &Path,
    root: Option<&Path>,
    jobs: usize,
    algorithm: Option<Algorithm>,
) -> Result<CheckReport> {
    let file = File::open(path).with_context(|| format!("open manifest {path:?}"))?;
    let manifest: Manifest = serde_json::from_reader(BufReader::new(file))
        .with_context(|| format!("read manifest {path:?}"))?;
    ensure!(
        manifest.version == VERSION,
        "unsupported manifest version {}",
        manifest.version
    );
    if let Some(algorithm) = algorithm {
        ensure!(
            manifest.algorithm == algorithm,
            "manifest uses {}, requested {algorithm}",
            manifest.algorithm
        );
    }
    let mut seen = BTreeSet::new();
    let entries = manifest
        .files
        .iter()
        .map(|record| {
            register_path(&mut seen, &record.path)?;
            let mut digest = DigestBytes::default();
            hex::decode_to_slice(&record.digest, &mut digest)
                .with_context(|| format!("invalid digest for {:?}", record.path))?;
            Ok((record, digest))
        })
        .collect::<Result<Vec<_>>>()?;

    let root: PathBuf = root.unwrap_or_else(|| parent(path)).components().collect();
    let metadata = fs::symlink_metadata(&root).with_context(|| format!("inspect root {root:?}"))?;
    ensure!(
        metadata.is_dir() && files::supported(&metadata),
        "expected a regular directory at {root:?}"
    );
    let root = root
        .canonicalize()
        .with_context(|| format!("resolve root {root:?}"))?;
    let files = files::map_parallel(&entries, jobs, |&(record, digest)| {
        let (status, detail) = match check_file(&root, record, digest, manifest.algorithm) {
            Ok(result) => result,
            Err(error) => (CheckStatus::Error, Some(format!("{error:#}"))),
        };
        Ok(FileCheck {
            path: record.path.clone(),
            status,
            detail,
        })
    })?;
    let ok = files.iter().all(|file| file.status == CheckStatus::Ok);
    Ok(CheckReport {
        algorithm: manifest.algorithm,
        ok,
        files,
    })
}
