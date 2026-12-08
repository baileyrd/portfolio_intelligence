//! Make a `portfolio-source-bundle-v1` from a repository at one exact commit through the
//! content ports (#1742, D155). Pure orchestration: it lists directories and reads files only
//! through [`TreeListPort`] and [`ContentReadPort`], so it needs no network of its own and is
//! tested with in-memory ports. Fetched text is only stored, never executed (D11).
use crate::code_graph::{
    SkippedFile, SourceBundle, SourceFile, BUNDLE_CONTRACT, MAX_FILES, MAX_FILE_BYTES,
};
use crate::content::{
    ContentRead, ContentReadPort, EntryKind, ListOutcome, ListRequest, TreeListPort,
};
use portfolio_domain::{
    content::ContentOutcome,
    source::{SourceReadError, SourceScope},
};
use std::collections::VecDeque;

/// Ceiling on `TreeListPort::list` calls per run: a bound on the walk, not a request budget. One
/// live call costs several HTTP requests (identity checks around it, the commit, one tree per path
/// segment) and file reads add more, so the HTTP budget is enforced separately, at the transport.
pub const MAX_DIRS: usize = 2_000;

/// The walk bounds of one run. A caller states them; anything above the ceiling is lowered to it
/// (the CLI refuses such a config before any request, so this is only a backstop).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_list_calls: usize,
    pub max_files: usize,
}

impl Limits {
    /// The most the bundle contract and this module allow.
    pub const CEILING: Limits = Limits {
        max_list_calls: MAX_DIRS,
        max_files: MAX_FILES,
    };

    /// Whether both bounds are non-zero and at or below the ceiling.
    pub fn is_valid(self) -> bool {
        (1..=Self::CEILING.max_list_calls).contains(&self.max_list_calls)
            && (1..=Self::CEILING.max_files).contains(&self.max_files)
    }
}

/// The bundle and whether it is gap-free. An incomplete bundle is still valid input: each skipped
/// entry becomes a gap in the graph, so no answer built from it claims to be exhaustive.
#[derive(Debug, Eq, PartialEq)]
pub struct Produced {
    pub bundle: SourceBundle,
    pub complete: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum ProduceError {
    /// A denial: nothing is written, and no further file is read (D45, D74).
    Unauthorized,
    /// More `*.rs` files than the caller's bound (at most the bundle contract's).
    TooManyFiles,
}

/// One repository at `commit`. Directories are walked breadth first in name order; hidden
/// directories and `target` are skipped as the local `code-bundle` does.
pub fn produce(
    lister: &impl TreeListPort,
    reader: &impl ContentReadPort,
    scope: &SourceScope,
    repository_id: &str,
    commit: &str,
    limits: Limits,
) -> Result<Produced, ProduceError> {
    let max_files = limits.max_files.min(MAX_FILES);
    let max_lists = limits.max_list_calls.min(MAX_DIRS);
    let (paths, mut skipped) = discover(lister, scope, repository_id, commit, max_lists)?;
    if paths.len() > max_files {
        return Err(ProduceError::TooManyFiles);
    }
    let mut files = Vec::new();
    for path in paths {
        let request = ContentRead {
            scope,
            repository_id,
            commit,
            path: &path,
            max_bytes: MAX_FILE_BYTES,
        };
        match reader.read(&request) {
            Ok(ContentOutcome::Found { file })
                if file.path == path
                    && file.commit == commit
                    && file.repository_id == repository_id =>
            {
                files.push(SourceFile {
                    path,
                    text: file.text,
                });
            }
            Ok(outcome) => skipped.push(skip(path, outcome_reason(&outcome))),
            Err(SourceReadError::Unauthorized) => return Err(ProduceError::Unauthorized),
            Err(_) => skipped.push(skip(path, "unavailable")),
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    let complete = skipped.is_empty();
    Ok(Produced {
        bundle: SourceBundle {
            contract: BUNDLE_CONTRACT.into(),
            repository_id: repository_id.into(),
            commit: commit.into(),
            files,
            skipped,
        },
        complete,
    })
}

fn skip(path: String, why: &str) -> SkippedFile {
    SkippedFile {
        path,
        why: why.into(),
    }
}

fn outcome_reason(outcome: &ContentOutcome) -> &'static str {
    match outcome {
        ContentOutcome::Found { .. } => "wrong revision",
        ContentOutcome::Truncated => "over the size bound",
        ContentOutcome::Missing => "missing at this commit",
        ContentOutcome::Unsupported => "symlink, submodule or not UTF-8",
        ContentOutcome::HashMismatch => "hash mismatch",
    }
}

fn wanted_dir(name: &str) -> bool {
    !name.starts_with('.') && name != "target"
}

/// Breadth-first listing. Returns the `*.rs` paths to fetch and the entries that could not be
/// listed or must not be read, so none disappears silently.
fn discover(
    lister: &impl TreeListPort,
    scope: &SourceScope,
    repository_id: &str,
    commit: &str,
    max_lists: usize,
) -> Result<(Vec<String>, Vec<SkippedFile>), ProduceError> {
    let (mut paths, mut skipped) = (Vec::new(), Vec::new());
    let mut queue: VecDeque<String> = VecDeque::from([String::new()]);
    let mut listed = 0;
    while let Some(dir) = queue.pop_front() {
        if listed == max_lists {
            skipped.push(skip(dir, "directory not listed: list-call cap"));
            continue;
        }
        listed += 1;
        let request = ListRequest {
            scope,
            repository_id,
            commit,
            dir: &dir,
        };
        let entries = match lister.list(&request) {
            Ok(ListOutcome::Entries(entries)) => entries,
            Ok(ListOutcome::Missing) => {
                skipped.push(skip(dir, "directory missing at this commit"));
                continue;
            }
            Err(SourceReadError::Unauthorized) => return Err(ProduceError::Unauthorized),
            Err(_) => {
                skipped.push(skip(dir, "directory unavailable"));
                continue;
            }
        };
        for entry in entries {
            let path = if dir.is_empty() {
                entry.name.clone()
            } else {
                format!("{dir}/{}", entry.name)
            };
            match entry.kind {
                EntryKind::Dir if wanted_dir(&entry.name) => queue.push_back(path),
                EntryKind::UnreadableDir if wanted_dir(&entry.name) => {
                    skipped.push(skip(path, "directory name cannot be read"));
                }
                EntryKind::File { size } if entry.name.ends_with(".rs") => {
                    if size > MAX_FILE_BYTES as u64 {
                        skipped.push(skip(path, "over the size bound"));
                    } else {
                        paths.push(path);
                    }
                }
                EntryKind::Unsupported if entry.name.ends_with(".rs") => {
                    skipped.push(skip(path, "symlink, submodule or unreadable name"));
                }
                _ => {}
            }
        }
    }
    Ok((paths, skipped))
}
