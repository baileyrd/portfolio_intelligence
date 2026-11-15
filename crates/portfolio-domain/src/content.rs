//! Revision-pinned content reads and deterministic README/docs extraction (#1031 MVP subset, D47).
//!
//! File text is untrusted evidence (D11): it is never executed or followed as instructions. A candidate
//! is an `inferred` reading of what documentation claims, never proof the behavior exists. Contract ids
//! are opaque and namespaced by [`ANALYZER`] and repository, so a changed analyzer cannot silently reuse old ids.
use crate::Status;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Analyzer identity and version; also the namespace of every extracted contract id.
pub const ANALYZER: &str = "docs-capabilities/1";
const MAX_EXCERPT: usize = 240;
const MAX_ID: usize = 64;

/// One bounded file read pinned to an exact commit.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContentFile {
    pub repository_id: String,
    pub path: String,
    pub commit: String,
    /// Source-supplied blob identity, opaque here.
    pub blob_id: String,
    pub text: String,
}

/// Per-file result. Each variant is a distinct, explicit state; none is an empty success.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ContentOutcome {
    Found { file: ContentFile },
    Truncated,
    Missing,
    Unsupported,
    HashMismatch,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapKind {
    Missing,
    Denied,
    Unavailable,
    Unsupported,
    Truncated,
    HashMismatch,
    WrongRevision,
    UnsafePath,
    OverFileLimit,
    NoCapabilitySection,
    InvalidContractId,
}

/// Something the analysis could not establish. Never evidence of absence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Gap {
    pub path: String,
    pub line: Option<u32>,
    pub kind: GapKind,
}

/// Exact provenance for a candidate.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Excerpt {
    pub commit: String,
    pub path: String,
    pub blob_id: String,
    /// SHA-256 of the file's exact UTF-8 bytes.
    pub sha256: String,
    pub line: u32,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Candidate {
    pub contract: String,
    pub label: String,
    pub status: Status,
    pub evidence: Excerpt,
    pub analyzer: String,
}

/// Safe, bounded, deterministic selection: root README first, then docs markdown, sorted.
/// Unsafe paths are reported, never read. Returns `(selected, gaps)`.
pub fn select_docs(paths: &[String], max_files: usize) -> (Vec<&str>, Vec<Gap>) {
    let mut gaps = Vec::new();
    let mut picked: Vec<(u8, &str)> = Vec::new();
    for p in paths {
        if !safe(p) {
            gaps.push(gap(p, None, GapKind::UnsafePath));
            continue;
        }
        let lower = p.to_ascii_lowercase();
        if !lower.contains('/') && lower.starts_with("readme") {
            picked.push((0, p));
        } else if lower.starts_with("docs/") && lower.ends_with(".md") {
            picked.push((1, p));
        }
    }
    picked.sort();
    picked.dedup();
    for (_, p) in picked.iter().skip(max_files) {
        gaps.push(gap(p, None, GapKind::OverFileLimit));
    }
    (
        picked.into_iter().take(max_files).map(|x| x.1).collect(),
        gaps,
    )
}

fn safe(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 256
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.chars().any(char::is_control)
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

fn gap(path: &str, line: Option<u32>, kind: GapKind) -> Gap {
    Gap {
        path: path.into(),
        line,
        kind,
    }
}

/// Extract candidates from one file. Bullets under a heading containing "capabilit" count; a heading
/// that also contains "planned" or "roadmap" marks them planned. Each bullet must start with a
/// backticked id. Anything else is reported as a gap, never guessed.
pub fn extract(file: &ContentFile) -> (Vec<Candidate>, Vec<Gap>) {
    let sha = format!("{:x}", Sha256::digest(file.text.as_bytes()));
    let (mut found, mut gaps, mut seen_section) = (Vec::new(), Vec::new(), false);
    let mut section: Option<Status> = None;
    for (i, line) in file.text.lines().enumerate() {
        let n = (i + 1) as u32;
        if line.starts_with('#') {
            let h = line.to_ascii_lowercase();
            section = h.contains("capabilit").then(|| {
                seen_section = true;
                if h.contains("planned") || h.contains("roadmap") {
                    Status::Planned
                } else {
                    Status::Observed
                }
            });
            continue;
        }
        let (Some(status), Some(item)) =
            (section, line.strip_prefix("- ").or(line.strip_prefix("* ")))
        else {
            continue;
        };
        let Some((id, label)) = split_item(item) else {
            gaps.push(gap(&file.path, Some(n), GapKind::InvalidContractId));
            continue;
        };
        found.push(Candidate {
            // Repository-scoped: equal names in two repositories never share a capability (D10).
            contract: format!("{ANALYZER}/{}/{id}", file.repository_id),
            label: label.into(),
            status,
            evidence: Excerpt {
                commit: file.commit.clone(),
                path: file.path.clone(),
                blob_id: file.blob_id.clone(),
                sha256: sha.clone(),
                line: n,
                text: line.chars().take(MAX_EXCERPT).collect(),
            },
            analyzer: ANALYZER.into(),
        });
    }
    if !seen_section {
        gaps.push(gap(&file.path, None, GapKind::NoCapabilitySection));
    }
    (found, gaps)
}

/// "`id`: label" -> (id, label). The id is restricted so it is safe as an opaque identifier.
fn split_item(item: &str) -> Option<(&str, &str)> {
    let rest = item.strip_prefix('`')?;
    let (id, tail) = rest.split_once('`')?;
    let ok = !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b));
    let label = tail.trim_start_matches([':', '-', ' ']).trim();
    ok.then_some((id, if label.is_empty() { id } else { label }))
}
