use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Metadata};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::files::{self, Algorithm, DigestBytes, Record, ScannedFile};

use crate::work::Work;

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
    work: &Work,
) -> Result<CreateReport> {
    let output_display = files::display_path(output)?;
    match fs::symlink_metadata(output) {
        Ok(_) => bail!("manifest already exists: {output:?}"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("inspect manifest path {output:?}"));
        }
    }

    let input = files::named_path(input)?;
    let (files, skipped) = files::scan(std::slice::from_ref(&input), work)?;
    // A manifest that leaves files out would pass a check it should fail.
    if let Some(skip) = skipped.first() {
        bail!("cannot read {:?}: {}", skip.path, skip.reason);
    }
    let base = if input.is_dir() {
        &input
    } else {
        input.parent().context("find manifest input parent")?
    };
    // Every name is looked at before any file is read.
    let mut named = Vec::with_capacity(files.len());
    let mut refused = Vec::new();
    for entry in &files {
        let relative = entry.path.strip_prefix(base)?;
        let path = relative
            .iter()
            .map(|part| part.to_str())
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join("/"));
        match path {
            Some(path) if validate_path(&path).is_ok() => named.push((entry, path)),
            _ => refused.push(format!("{relative:?}")),
        }
    }
    ensure!(
        refused.is_empty(),
        "names that are not portable to every system, rename or move these files: {}",
        refused.join(", ")
    );
    work.phase("Calculating manifest checksums", Some(named.len()));
    let records = files::map_parallel(&named, jobs, |(entry, path)| {
        let record = files::hash_record(entry, path.clone(), algorithm, work)?;
        work.advance();
        Ok(record)
    })?;
    let manifest = Manifest {
        version: VERSION,
        algorithm,
        files: records,
    };
    work.phase("Saving manifest", None);
    write_new_json(output, "manifest", &manifest, work)?;
    Ok(CreateReport {
        algorithm,
        manifest: output_display,
        files_written: manifest.files.len(),
    })
}

pub fn write_new_json(
    output: &Path,
    label: &'static str,
    data: &impl Serialize,
    work: &Work,
) -> Result<()> {
    work.check()?;
    wiz_base::save::create_with(output, |file| {
        let mut writer = BufWriter::new(work.write_through(file));
        serde_json::to_writer_pretty(&mut writer, data)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        // The file takes its name after this, so a cancelled save leaves nothing behind.
        work.check().map_err(io::Error::other)
    })
    .with_context(|| format!("save new {label} {output:?}"))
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
    work: &Work,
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
    let hashed = files::hash(&ScannedFile { path, size }, algorithm, false, work)?;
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

// Only resolve names when the manifest actually contains case variants.
// A case-sensitive tree may have both, including two distinct hard links.
fn check_aliases(root: &Path, files: &mut [FileCheck], work: &Work) -> Result<()> {
    let mut first = BTreeMap::new();
    let mut candidates = BTreeSet::new();
    for (index, file) in files.iter().enumerate() {
        work.check()?;
        if file.status == CheckStatus::Ok
            && let Some(previous) = first.insert(file.path.to_uppercase(), index)
        {
            candidates.extend([previous, index]);
        }
    }
    let mut names = BTreeMap::new();
    for index in candidates {
        work.check()?;
        let file = &mut files[index];
        match root.join(&file.path).canonicalize() {
            Ok(path) => {
                if let Some(other) = names.insert(path, file.path.clone()) {
                    file.status = CheckStatus::Error;
                    file.detail = Some(format!("same destination name as {other:?}"));
                }
            }
            Err(error) => {
                file.status = CheckStatus::Error;
                file.detail = Some(format!("could not resolve file name: {error}"));
            }
        }
    }
    Ok(())
}

pub fn check(
    path: &Path,
    root: Option<&Path>,
    jobs: usize,
    algorithm: Option<Algorithm>,
    work: &Work,
) -> Result<CheckReport> {
    work.phase("Reading manifest", None);
    work.check()?;
    let file = File::open(path).with_context(|| format!("open manifest {path:?}"))?;
    let manifest: Manifest = serde_json::from_reader(BufReader::new(work.read_through(file)))
        .with_context(|| format!("read manifest {path:?}"))?;
    ensure!(
        manifest.version == VERSION,
        "unsupported manifest version {}",
        manifest.version
    );
    ensure!(!manifest.files.is_empty(), "manifest lists no files");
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
            work.check()?;
            register_path(&mut seen, &record.path)?;
            let mut digest = DigestBytes::default();
            hex::decode_to_slice(&record.digest, &mut digest)
                .with_context(|| format!("invalid digest for {:?}", record.path))?;
            Ok((record, digest))
        })
        .collect::<Result<Vec<_>>>()?;

    drop(seen);
    let root: PathBuf = root.unwrap_or_else(|| parent(path)).components().collect();
    // The root itself may be a link, as /tmp is on macOS. Links below it are refused.
    let root = root
        .canonicalize()
        .with_context(|| format!("inspect root {root:?}"))?;
    ensure!(root.is_dir(), "expected a directory at {root:?}");
    work.phase("Verifying listed files", Some(entries.len()));
    let mut files = files::map_parallel(&entries, jobs, |&(record, digest)| {
        work.check()?;
        let (status, detail) = match check_file(&root, record, digest, manifest.algorithm, work) {
            Ok(result) => result,
            Err(error) => {
                work.check()?;
                (CheckStatus::Error, Some(format!("{error:#}")))
            }
        };
        work.advance();
        Ok(FileCheck {
            path: record.path.clone(),
            status,
            detail,
        })
    })?;
    work.check()?;
    check_aliases(&root, &mut files, work)?;
    let ok = files.iter().all(|file| file.status == CheckStatus::Ok);
    Ok(CheckReport {
        algorithm: manifest.algorithm,
        ok,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_manifest_stays_unwritten_and_exports_cannot_clobber() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source");
        fs::write(&source, b"example").unwrap();
        let output = directory.path().join("checksums.json");
        let work = Work::tracked();
        work.cancel();
        assert!(create(&source, &output, 1, Algorithm::Blake3, &work).is_err());
        assert!(!output.exists());

        fs::write(&output, b"previous").unwrap();
        assert!(write_new_json(&output, "report", &42, &Work::default()).is_err());
        assert_eq!(fs::read(output).unwrap(), b"previous");
    }
}
