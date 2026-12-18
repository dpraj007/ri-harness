//! Which spelling of a path `read` and `edit` work on: Pi's `findExisting`/`findFile` from
//! `packages/coding-agent/src/core/tools/path-utils.ts` (MIT, Copyright (c) 2026 Earendil Inc.),
//! for the local file system.
//!
//! A path with a single spelling is checked with `access` alone. With several, each is asked about
//! with `lstat` in order until one names an entry (so a folder or a dangling link named as written
//! wins and the tool reports why it cannot use it); only ENOENT moves on to the next spelling. The
//! entry found is then checked with `access`. When none names an entry, the error is the first
//! `lstat` absence, on the path as written.

use crate::node_errors::NodeError;
use crate::nodefs::{self, AccessMode};
use crate::paths::PathCandidate;

/// The spelling the tool works on, or what failed and on which spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileLookup {
    Found(PathCandidate),
    Failed(PathCandidate, NodeError),
}

pub fn find_file(candidates: &[PathCandidate], mode: AccessMode) -> FileLookup {
    let Some(written) = candidates.first() else {
        let empty = PathCandidate { spelling: String::new(), absolute: String::new() };
        let error = NodeError { code: "ENOENT".to_string(), message: "no path given".to_string() };
        return FileLookup::Failed(empty, error);
    };
    if candidates.len() == 1 {
        return checked(written, mode);
    }
    let mut absence: Option<NodeError> = None;
    for candidate in candidates {
        match nodefs::lstat(candidate.absolute.as_str()) {
            Ok(()) => return checked(candidate, mode),
            Err((error, true)) => {
                if absence.is_none() {
                    absence = Some(error);
                }
            }
            Err((error, false)) => return FileLookup::Failed(candidate.clone(), error),
        }
    }
    let error = absence.unwrap_or_else(|| NodeError { code: "ENOENT".to_string(), message: String::new() });
    FileLookup::Failed(written.clone(), error)
}

fn checked(candidate: &PathCandidate, mode: AccessMode) -> FileLookup {
    match nodefs::access(candidate.absolute.as_str(), mode) {
        Ok(()) => FileLookup::Found(candidate.clone()),
        Err(error) => FileLookup::Failed(candidate.clone(), error),
    }
}
