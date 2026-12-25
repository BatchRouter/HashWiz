use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::files::{self, Algorithm, DigestBytes, HashedFile, ScannedFile, Skipped};
use crate::work::Work;

#[derive(Serialize)]
pub struct DuplicateReport {
    pub algorithm: Algorithm,
    pub files_scanned: usize,
    pub groups: Vec<Group>,
    pub reclaimable_bytes: u64,
    pub skipped: Vec<Skipped>,
}

#[derive(Serialize)]
pub struct Group {
    pub size: u64,
    pub digest: String,
    pub paths: Vec<String>,
    pub reclaimable_bytes: u64,
}

type Candidate<'a> = (&'a ScannedFile, HashedFile);

fn compare_bucket(
    size: u64,
    digest: DigestBytes,
    candidates: &[Candidate<'_>],
    work: &Work,
) -> Result<(Vec<Group>, Vec<Skipped>)> {
    let mut skipped = Vec::new();
    let mut identities = BTreeSet::new();
    let mut matches: Vec<Vec<&Candidate<'_>>> = Vec::new();
    'candidate: for candidate in candidates {
        work.check()?;
        let id = candidate.1.id.context("candidate is missing its file ID")?;
        if !identities.insert(id) {
            continue;
        }
        let mut index = 0;
        while index < matches.len() {
            let first = matches[index][0];
            match files::same_contents((first.0, &first.1), (candidate.0, &candidate.1), work) {
                Ok(true) => {
                    matches[index].push(candidate);
                    continue 'candidate;
                }
                Ok(false) => index += 1,
                Err(error) => {
                    work.check()?;
                    // Blame the right file, so that one that changed does not
                    // take the others with it.
                    let Err(changed) = files::unchanged(first.0, &first.1) else {
                        skipped.push(Skipped::new(&candidate.0.path, &error));
                        continue 'candidate;
                    };
                    skipped.push(Skipped::new(&first.0.path, &changed));
                    matches[index].remove(0);
                    if matches[index].is_empty() {
                        matches.remove(index);
                    }
                }
            }
        }
        matches.push(vec![candidate]);
    }

    let groups = matches
        .into_iter()
        .filter(|group| group.len() > 1)
        .map(|group| {
            let paths = group
                .iter()
                .map(|(entry, _)| files::display_path(&entry.path))
                .collect::<Result<Vec<_>>>()?;
            let reclaimable_bytes = size
                .checked_mul((paths.len() - 1) as u64)
                .context("duplicate group size exceeds the supported total")?;
            Ok(Group {
                size,
                digest: hex::encode(digest),
                paths,
                reclaimable_bytes,
            })
        })
        .collect::<Result<_>>()?;
    Ok((groups, skipped))
}

pub fn find(
    paths: &[PathBuf],
    algorithm: Algorithm,
    jobs: usize,
    work: &Work,
) -> Result<DuplicateReport> {
    let (entries, mut skipped) = files::scan(paths, work)?;
    let mut size_counts = BTreeMap::<u64, usize>::new();
    for entry in &entries {
        work.check()?;
        *size_counts.entry(entry.size).or_default() += 1;
    }
    let candidates: Vec<_> = entries
        .iter()
        .filter(|entry| size_counts[&entry.size] > 1)
        .collect();
    work.phase("Hashing same-size files", Some(candidates.len()));
    let hashed = files::map_parallel(&candidates, jobs, |&entry| {
        // A name that reports cannot hold is found before the file is read.
        let hashed = files::display_path(&entry.path)
            .and_then(|_| files::hash(entry, algorithm, true, work));
        let hashed = files::or_skip(&entry.path, work, hashed)?;
        work.advance();
        Ok(hashed.map(|hashed| (entry, hashed)))
    })?;
    let mut buckets = BTreeMap::<_, Vec<_>>::new();
    for result in hashed {
        work.check()?;
        let (entry, hashed) = match result {
            Ok(candidate) => candidate,
            Err(skip) => {
                skipped.push(skip);
                continue;
            }
        };
        buckets
            .entry((entry.size, hashed.digest))
            .or_default()
            .push((entry, hashed));
    }
    let buckets: Vec<_> = buckets
        .into_iter()
        .filter(|(_, group)| group.len() > 1)
        .collect();
    work.phase("Comparing matching contents", Some(buckets.len()));
    let compared = files::map_parallel(&buckets, jobs, |((size, digest), group)| {
        let matches = compare_bucket(*size, *digest, group, work)?;
        work.advance();
        Ok(matches)
    })?;
    let mut groups = Vec::new();
    for (matches, skips) in compared {
        groups.extend(matches);
        skipped.extend(skips);
    }
    skipped.sort_by(|first, second| first.path.cmp(&second.path));
    groups.sort_by(|first, second| {
        second
            .reclaimable_bytes
            .cmp(&first.reclaimable_bytes)
            .then_with(|| first.paths.cmp(&second.paths))
    });
    let reclaimable_bytes = groups.iter().try_fold(0_u64, |total, group| {
        total
            .checked_add(group.reclaimable_bytes)
            .context("duplicate bytes exceed the supported total")
    })?;
    work.check()?;
    Ok(DuplicateReport {
        algorithm,
        files_scanned: entries.len(),
        groups,
        reclaimable_bytes,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn splits_a_digest_bucket_when_contents_differ() {
        let temp = tempfile::tempdir().unwrap();
        let entries = ["first", "second", "third"].map(|name| ScannedFile {
            path: temp.path().join(name),
            size: 3,
        });
        for (entry, content) in entries.iter().zip([b"abc", b"abd", b"abd"]) {
            fs::write(&entry.path, content).unwrap();
        }
        let candidates: Vec<_> = entries
            .iter()
            .map(|entry| {
                (
                    entry,
                    files::hash(entry, Algorithm::Blake3, true, &Work::default()).unwrap(),
                )
            })
            .collect();
        let (groups, skipped) = compare_bucket(3, [0; 32], &candidates, &Work::default()).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        assert!(groups[0].paths.iter().all(|path| !path.ends_with("first")));
    }

    #[test]
    fn a_file_that_changes_before_comparing_is_skipped_alone() {
        let temp = tempfile::tempdir().unwrap();
        let entries = ["first", "second", "third", "fourth"].map(|name| ScannedFile {
            path: temp.path().join(name),
            size: 3,
        });
        for entry in &entries {
            fs::write(&entry.path, b"abc").unwrap();
        }
        let candidates: Vec<_> = entries
            .iter()
            .map(|entry| {
                (
                    entry,
                    files::hash(entry, Algorithm::Blake3, true, &Work::default()).unwrap(),
                )
            })
            .collect();
        // One that others are compared against, and one that is compared.
        fs::write(&entries[0].path, b"longer").unwrap();
        fs::write(&entries[2].path, b"longer").unwrap();
        let (groups, skipped) = compare_bucket(3, [0; 32], &candidates, &Work::default()).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        assert_eq!(skipped.len(), 2);
        assert!(skipped[0].path.ends_with("first"));
        assert!(skipped[1].path.ends_with("third"));
    }
}
