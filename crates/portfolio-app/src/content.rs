//! Bounded, revision-pinned extraction over a content-read port (#1031 MVP subset, D47).
use portfolio_domain::content::{
    bound_gaps, extract, gap, select_docs, Candidate, ContentOutcome, Gap, GapKind,
};
use portfolio_domain::source::{SourceReadError, SourceScope};

/// One file read, pinned to an exact commit of one repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentRead<'a> {
    pub scope: &'a SourceScope,
    pub repository_id: &'a str,
    pub commit: &'a str,
    pub path: &'a str,
    pub max_bytes: usize,
}

/// Reads one file at one commit. Implementations must recheck the effective grant on every call,
/// including cached reads (D43), and must not follow a moving ref. Listing paths is out of scope.
pub trait ContentReadPort {
    fn read(&self, request: &ContentRead) -> Result<ContentOutcome, SourceReadError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_files: usize,
    pub max_bytes_per_file: usize,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Extraction {
    pub candidates: Vec<Candidate>,
    /// Everything that could not be established. Not evidence of absence. A query layer must
    /// give denied and missing the same non-disclosing marker (C4).
    pub gaps: Vec<Gap>,
}

/// Select, read and extract. `paths` is the caller's tree listing for `commit`. A truncated file
/// yields no candidates (a prefix could hide a section) and an explicit gap.
pub fn extract_repository(
    port: &impl ContentReadPort,
    scope: &SourceScope,
    repository_id: &str,
    commit: &str,
    paths: &[String],
    limits: Limits,
) -> Extraction {
    let (selected, mut gaps) = select_docs(paths, limits.max_files);
    let mut candidates = Vec::new();
    if selected.is_empty() {
        gaps.push(gap("", None, GapKind::NoDocs));
    }
    let mut refused = false;
    for path in selected {
        // A denial is repository-level: later files are not read but each is still named (D74).
        if refused {
            gaps.push(gap(path, None, GapKind::Denied));
            continue;
        }
        let request = ContentRead {
            scope,
            repository_id,
            commit,
            path,
            max_bytes: limits.max_bytes_per_file,
        };
        let kind = match port.read(&request) {
            Ok(ContentOutcome::Found { file })
                if file.commit != commit
                    || file.path != path
                    || file.repository_id != repository_id =>
            {
                GapKind::WrongRevision
            }
            Ok(ContentOutcome::Found { file }) if file.text.len() > limits.max_bytes_per_file => {
                GapKind::Truncated
            }
            Ok(ContentOutcome::Found { file }) => {
                let (c, g) = extract(&file);
                candidates.extend(c);
                gaps.extend(g);
                continue;
            }
            Ok(ContentOutcome::Truncated) => GapKind::Truncated,
            Ok(ContentOutcome::Missing) => GapKind::Missing,
            Ok(ContentOutcome::Unsupported) => GapKind::Unsupported,
            Ok(ContentOutcome::HashMismatch) => GapKind::HashMismatch,
            Err(SourceReadError::Unauthorized) => GapKind::Denied,
            Err(_) => GapKind::Unavailable,
        };
        gaps.push(gap(path, None, kind));
        refused = kind == GapKind::Denied;
    }
    Extraction {
        candidates,
        gaps: bound_gaps(gaps),
    }
}
