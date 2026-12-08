//! Bounded, revision-pinned extraction over a content-read port (#1031 MVP subset, D47).
use portfolio_domain::content::{
    bound_gaps, extract, gap, select_docs, Candidate, ContentFile, ContentOutcome, Gap, GapKind,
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
/// including cached reads (D43), and must not follow a moving ref. Listing is the separate
/// [`TreeListPort`].
pub trait ContentReadPort {
    fn read(&self, request: &ContentRead) -> Result<ContentOutcome, SourceReadError>;
}

/// One directory of one repository, pinned to an exact commit. `dir` is `""` for the root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListRequest<'a> {
    pub scope: &'a SourceScope,
    pub repository_id: &'a str,
    pub commit: &'a str,
    pub dir: &'a str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EntryKind {
    File {
        size: u64,
    },
    Dir,
    /// A directory whose name the port cannot address safely. It is never descended; the
    /// caller should record that its contents were not seen.
    UnreadableDir,
    /// Symlink, submodule or a file name that cannot be read safely. Never read or descended.
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirEntry {
    pub name: String,
    pub kind: EntryKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ListOutcome {
    /// Direct children, sorted by name, names unique.
    Entries(Vec<DirEntry>),
    /// The commit, the directory or a path segment is absent or not a directory.
    Missing,
}

/// Lists the direct children of one directory at one exact commit: one level per call, never
/// recursive, same grant recheck and pinning rules as [`ContentReadPort`] (D43, D155). An
/// incomplete or ambiguous listing is an error, never a short success.
pub trait TreeListPort {
    fn list(&self, request: &ListRequest) -> Result<ListOutcome, SourceReadError>;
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

/// Read one file and classify every non-success as its distinct gap. A file that is not exactly the
/// requested repository, commit and path is `WrongRevision`; one over the bound is `Truncated`.
pub fn read_file(
    port: &impl ContentReadPort,
    scope: &SourceScope,
    repository_id: &str,
    commit: &str,
    path: &str,
    max_bytes: usize,
) -> Result<ContentFile, GapKind> {
    let request = ContentRead {
        scope,
        repository_id,
        commit,
        path,
        max_bytes,
    };
    match port.read(&request) {
        Ok(ContentOutcome::Found { file })
            if file.commit != commit
                || file.path != path
                || file.repository_id != repository_id =>
        {
            Err(GapKind::WrongRevision)
        }
        Ok(ContentOutcome::Found { file }) if file.text.len() > max_bytes => {
            Err(GapKind::Truncated)
        }
        Ok(ContentOutcome::Found { file }) => Ok(file),
        Ok(ContentOutcome::Truncated) => Err(GapKind::Truncated),
        Ok(ContentOutcome::Missing) => Err(GapKind::Missing),
        Ok(ContentOutcome::Unsupported) => Err(GapKind::Unsupported),
        Ok(ContentOutcome::HashMismatch) => Err(GapKind::HashMismatch),
        Err(SourceReadError::Unauthorized) => Err(GapKind::Denied),
        Err(_) => Err(GapKind::Unavailable),
    }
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
        match read_file(
            port,
            scope,
            repository_id,
            commit,
            path,
            limits.max_bytes_per_file,
        ) {
            Ok(file) => {
                let (c, g) = extract(&file);
                candidates.extend(c);
                gaps.extend(g);
            }
            Err(kind) => {
                gaps.push(gap(path, None, kind));
                refused = kind == GapKind::Denied;
            }
        }
    }
    Extraction {
        candidates,
        gaps: bound_gaps(gaps),
    }
}
