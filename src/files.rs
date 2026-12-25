use std::collections::BTreeMap;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, ensure};
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;
use ring::digest::{Context as HashContext, SHA256};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::work::Work;

const BUFFER_SIZE: usize = 128 * 1024;
pub type DigestBytes = [u8; 32];

#[derive(Clone, Copy, Eq, PartialEq, clap::ValueEnum, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Algorithm {
    Blake3,
    Sha256,
}

impl std::fmt::Display for Algorithm {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Blake3 => "blake3",
            Self::Sha256 => "sha256",
        })
    }
}

pub fn default_jobs() -> usize {
    std::thread::available_parallelism().map_or(1, |count| count.get().min(8))
}

#[derive(Serialize)]
pub struct HashReport {
    pub algorithm: Algorithm,
    pub files: Vec<Record>,
    pub skipped: Vec<Skipped>,
}

/// A file or folder that is missing from the results.
#[derive(Serialize)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
}

impl Skipped {
    pub fn new(path: &Path, error: &anyhow::Error) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
            reason: error.root_cause().to_string(),
        }
    }
}

/// Turns the failure of one file into a skip, so that the others still get results.
pub fn or_skip<T>(
    path: &Path,
    work: &Work,
    result: Result<T>,
) -> Result<std::result::Result<T, Skipped>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(error) => {
            work.check()?;
            Ok(Err(Skipped::new(path, &error)))
        }
    }
}

pub fn hash_paths(
    paths: &[PathBuf],
    jobs: usize,
    algorithm: Algorithm,
    work: &Work,
) -> Result<HashReport> {
    let (entries, mut skipped) = scan(paths, work)?;
    work.phase("Calculating checksums", Some(entries.len()));
    let results = map_parallel(&entries, jobs, |entry| {
        let record =
            display_path(&entry.path).and_then(|path| hash_record(entry, path, algorithm, work));
        let record = or_skip(&entry.path, work, record)?;
        work.advance();
        Ok(record)
    })?;
    let mut files = Vec::with_capacity(results.len());
    for result in results {
        match result {
            Ok(record) => files.push(record),
            Err(skip) => skipped.push(skip),
        }
    }
    skipped.sort_by(|first, second| first.path.cmp(&second.path));
    work.check()?;
    Ok(HashReport {
        algorithm,
        files,
        skipped,
    })
}

/// A link the user names is followed. Links found below it are not.
pub fn named_path(path: &Path) -> Result<PathBuf> {
    let path: PathBuf = path.components().collect();
    let inspect = || format!("inspect {path:?}");
    if fs::symlink_metadata(&path)
        .with_context(inspect)?
        .file_type()
        .is_symlink()
    {
        return path.canonicalize().with_context(inspect);
    }
    Ok(path)
}

pub struct ScannedFile {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub path: String,
    pub size: u64,
    pub digest: String,
}

#[derive(Eq, PartialEq)]
struct Stamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    changed: (i64, i64),
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct FileId(u64, u128);

pub struct HashedFile {
    pub digest: DigestBytes,
    pub id: Option<FileId>,
    stamp: Stamp,
}

pub fn map_parallel<T: Sync, R: Send>(
    items: &[T],
    jobs: usize,
    run: impl Fn(&T) -> Result<R> + Sync + Send,
) -> Result<Vec<R>> {
    let threads = jobs.min(items.len());
    if threads < 2 {
        return items.iter().map(run).collect();
    }
    let pool = ThreadPoolBuilder::new().num_threads(threads).build()?;
    pool.install(|| items.par_iter().map(run).collect())
}

/// Lists the files under the paths, and what could not be looked into.
pub fn scan(paths: &[PathBuf], work: &Work) -> Result<(Vec<ScannedFile>, Vec<Skipped>)> {
    work.phase("Finding files", None);
    let mut files = BTreeMap::new();
    let mut skipped = Vec::new();
    for path in paths {
        work.check()?;
        let path = named_path(path)?;
        let metadata = fs::symlink_metadata(&path).with_context(|| format!("inspect {path:?}"))?;
        ensure!(
            supported(&metadata),
            "expected a regular file or directory at {path:?}"
        );
        if metadata.is_file() {
            if files.insert(path, metadata.len()).is_none() {
                work.advance();
            }
            continue;
        }
        let mut entries = WalkDir::new(&path)
            .min_depth(1)
            .follow_links(false)
            .follow_root_links(false)
            .into_iter();
        while let Some(entry) = entries.next() {
            work.check()?;
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    let at = error.path().unwrap_or(&path).to_owned();
                    skipped.push(Skipped::new(&at, &error.into()));
                    continue;
                }
            };
            if entry.file_type().is_symlink() {
                continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    skipped.push(Skipped::new(entry.path(), &error.into()));
                    continue;
                }
            };
            if !supported(&metadata) {
                if entry.file_type().is_dir() {
                    entries.skip_current_dir();
                }
                continue;
            }
            if metadata.is_file() && files.insert(entry.into_path(), metadata.len()).is_none() {
                work.advance();
            }
        }
    }
    skipped.sort_by(|first, second| first.path.cmp(&second.path));
    skipped.dedup_by(|first, second| first.path == second.path);
    let files = files
        .into_iter()
        .map(|(path, size)| ScannedFile { path, size })
        .collect();
    Ok((files, skipped))
}

pub fn supported(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_file() || metadata.is_dir()
}

pub fn display_path(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .with_context(|| format!("path is not valid UTF-8: {path:?}"))
}

fn open_regular(path: &Path) -> Result<(File, Stamp)> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let stamp = stamp(&file)?;
    Ok((file, stamp))
}

fn stamp(file: &File) -> Result<Stamp> {
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && supported(&metadata),
        "expected a regular file"
    );
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Stamp {
        size: metadata.len(),
        modified: metadata.modified()?,
        #[cfg(unix)]
        changed: (metadata.ctime(), metadata.ctime_nsec()),
    })
}

#[cfg(unix)]
fn file_id(file: &File) -> io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok(FileId(metadata.dev(), metadata.ino().into()))
}

#[cfg(windows)]
fn file_id(file: &File) -> io::Result<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ID_INFO, FileIdInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };

    let mut info = FILE_ID_INFO::default();
    // Both calls write to an initialized struct with the layout required by Windows.
    let found = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if found != 0 && info.FileId.Identifier != [0; 16] {
        return Ok(FileId(
            info.VolumeSerialNumber,
            u128::from_le_bytes(info.FileId.Identifier),
        ));
    }

    let mut fallback = BY_HANDLE_FILE_INFORMATION::default();
    let found = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut fallback) };
    if found == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (u64::from(fallback.nFileIndexHigh) << 32) | u64::from(fallback.nFileIndexLow);
    if index == 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "filesystem did not supply a file ID",
        ));
    }
    Ok(FileId(fallback.dwVolumeSerialNumber.into(), index.into()))
}

fn read_data(file: &mut File, work: &Work, mut update: impl FnMut(&[u8])) -> Result<u64> {
    let mut buffer = [0; BUFFER_SIZE];
    let mut total = 0;
    loop {
        work.check()?;
        match file.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(count) => {
                update(&buffer[..count]);
                total += count as u64;
                work.read(count as u64);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

fn hash_inner(
    entry: &ScannedFile,
    algorithm: Algorithm,
    identify: bool,
    work: &Work,
) -> Result<HashedFile> {
    work.check()?;
    let (mut file, before) = open_regular(&entry.path)?;
    ensure!(entry.size == before.size, "size changed during scan");
    let (digest, total) = match algorithm {
        Algorithm::Blake3 => {
            let mut hasher = blake3::Hasher::new();
            let total = read_data(&mut file, work, |bytes| {
                hasher.update(bytes);
            })?;
            (*hasher.finalize().as_bytes(), total)
        }
        Algorithm::Sha256 => {
            let mut hasher = HashContext::new(&SHA256);
            let total = read_data(&mut file, work, |bytes| hasher.update(bytes))?;
            (hasher.finish().as_ref().try_into()?, total)
        }
    };
    ensure!(
        total == before.size && before == stamp(&file)?,
        "file changed while hashing"
    );
    let id = identify.then(|| file_id(&file)).transpose()?;
    Ok(HashedFile {
        digest,
        id,
        stamp: before,
    })
}

pub fn hash(
    entry: &ScannedFile,
    algorithm: Algorithm,
    identify: bool,
    work: &Work,
) -> Result<HashedFile> {
    hash_inner(entry, algorithm, identify, work).with_context(|| format!("hash {:?}", entry.path))
}

pub fn hash_record(
    entry: &ScannedFile,
    path: String,
    algorithm: Algorithm,
    work: &Work,
) -> Result<Record> {
    Ok(Record {
        path,
        size: entry.size,
        digest: hex::encode(hash(entry, algorithm, false, work)?.digest),
    })
}

fn reopen_verified(entry: &ScannedFile, hashed: &HashedFile) -> Result<File> {
    let (file, current) = open_regular(&entry.path)?;
    ensure!(
        hashed.stamp == current && hashed.id == Some(file_id(&file)?),
        "file changed after hashing"
    );
    Ok(file)
}

/// Fails when the file is no longer the one that was hashed.
pub fn unchanged(entry: &ScannedFile, hashed: &HashedFile) -> Result<()> {
    reopen_verified(entry, hashed).map(drop)
}

pub fn same_contents(
    first: (&ScannedFile, &HashedFile),
    second: (&ScannedFile, &HashedFile),
    work: &Work,
) -> Result<bool> {
    work.check()?;
    let mut left =
        reopen_verified(first.0, first.1).with_context(|| format!("compare {:?}", first.0.path))?;
    let mut right = reopen_verified(second.0, second.1)
        .with_context(|| format!("compare {:?}", second.0.path))?;
    let mut left_buffer = [0; BUFFER_SIZE];
    let mut right_buffer = [0; BUFFER_SIZE];
    let mut remaining = first.0.size;
    let mut equal = true;
    while remaining > 0 {
        work.check()?;
        let count = remaining.min(BUFFER_SIZE as u64) as usize;
        left.read_exact(&mut left_buffer[..count])?;
        right.read_exact(&mut right_buffer[..count])?;
        work.read(count as u64 * 2);
        if left_buffer[..count] != right_buffer[..count] {
            equal = false;
            break;
        }
        remaining -= count as u64;
    }
    ensure!(
        first.1.stamp == stamp(&left)? && second.1.stamp == stamp(&right)?,
        "file changed while comparing {:?} and {:?}",
        first.0.path,
        second.0.path
    );
    Ok(equal)
}
