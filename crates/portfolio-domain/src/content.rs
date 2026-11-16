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
const MAX_LABEL: usize = 120;
/// Longest path ever read; gap paths are capped here too, so no readable path is cut.
const MAX_PATH: usize = 256;
/// Upper bound on reported benign gaps per extraction; the last one is `TooManyGaps` when exceeded.
/// Failure gaps ([`GapKind::is_failure`]) are never dropped.
pub const MAX_GAPS: usize = 100;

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
    /// Repository-level: no root README or docs markdown to read.
    NoDocs,
    /// Repository-level: more benign gaps than [`MAX_GAPS`]; the rest were dropped.
    TooManyGaps,
}

impl GapKind {
    /// A read that failed rather than a benign absence: makes an extraction incomplete and is
    /// never dropped by [`bound_gaps`].
    pub fn is_failure(self) -> bool {
        matches!(
            self,
            Self::Denied | Self::Unavailable | Self::HashMismatch | Self::WrongRevision
        )
    }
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
    pub repository_id: String,
    /// The documented id as written, without namespace.
    pub name: String,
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
        if is_readme(&lower) {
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

/// Root README text files only: `readme`, `readme.md`, `readme.markdown`, `readme.txt` (lowercased).
fn is_readme(lower: &str) -> bool {
    matches!(
        lower,
        "readme" | "readme.md" | "readme.markdown" | "readme.txt"
    )
}

/// Keep every failure gap and at most [`MAX_GAPS`] benign gaps, in order. Over the cap, the
/// first `MAX_GAPS - 1` benign gaps stay, followed by one `TooManyGaps` marker. Apply once, to an
/// extraction's final list.
pub fn bound_gaps(gaps: Vec<Gap>) -> Vec<Gap> {
    let over = gaps.iter().filter(|g| !g.kind.is_failure()).count() > MAX_GAPS;
    if !over {
        return gaps;
    }
    let (mut kept, mut room) = (Vec::new(), MAX_GAPS - 1);
    for g in gaps {
        if !g.kind.is_failure() {
            if room == 0 {
                continue;
            }
            room -= 1;
        }
        kept.push(g);
    }
    kept.push(gap("", None, GapKind::TooManyGaps));
    kept
}

/// Drop control characters and cap length, so untrusted text is safe to print.
fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

fn safe(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= MAX_PATH
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.chars().any(char::is_control)
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// A gap with its untrusted path sanitised and capped.
pub fn gap(path: &str, line: Option<u32>, kind: GapKind) -> Gap {
    Gap {
        path: clean(path, MAX_PATH),
        line,
        kind,
    }
}

/// Extract candidates from one file. Bullets in a section whose heading contains "capabilit" count,
/// including under its deeper sub-headings; a heading containing "planned" or "roadmap" marks its
/// bullets planned. Fenced code blocks are skipped. Each bullet must start with a backticked id.
/// Only column-0 `- ` and `* ` bullets are read; indented, `+` and numbered items in a capability
/// section are reported as `invalid_contract_id` gaps. Anything else is a gap, never guessed.
pub fn extract(file: &ContentFile) -> (Vec<Candidate>, Vec<Gap>) {
    let sha = format!("{:x}", Sha256::digest(file.text.as_bytes()));
    let (mut found, mut gaps, mut seen_section) = (Vec::new(), Vec::new(), false);
    // Open headings of the current capability section, outermost first: (level, status).
    let mut section: Vec<(usize, Status)> = Vec::new();
    let mut open_fence: Option<(u8, usize)> = None;
    for (i, line) in file.text.lines().enumerate() {
        let n = (i + 1) as u32;
        if let Some((mark, run, bare)) = fence(line) {
            open_fence = match open_fence {
                None => Some((mark, run)),
                Some((m, r)) if m == mark && run >= r && bare => None,
                still_open => still_open,
            };
            continue;
        }
        if open_fence.is_some() {
            continue;
        }
        if let Some((level, text)) = heading(line) {
            let h = text.to_ascii_lowercase();
            let planned = h.contains("planned") || h.contains("roadmap");
            section.retain(|&(l, _)| l < level);
            let parent = match section.last() {
                Some(&(_, s)) => s,
                None if h.contains("capabilit") => {
                    seen_section = true;
                    Status::Observed
                }
                None => continue,
            };
            section.push((level, if planned { Status::Planned } else { parent }));
            continue;
        }
        let Some(&(_, status)) = section.last() else {
            continue;
        };
        let Some(item) = line.strip_prefix("- ").or(line.strip_prefix("* ")) else {
            if is_other_bullet(line) {
                gaps.push(gap(&file.path, Some(n), GapKind::InvalidContractId));
            }
            continue;
        };
        let Some((id, label)) = split_item(item) else {
            gaps.push(gap(&file.path, Some(n), GapKind::InvalidContractId));
            continue;
        };
        found.push(Candidate {
            repository_id: file.repository_id.clone(),
            name: id.into(),
            // Repository-scoped: equal names in two repositories never share a capability (D10).
            contract: format!("{ANALYZER}/{}/{id}", file.repository_id),
            label: clean(label, MAX_LABEL),
            status,
            evidence: Excerpt {
                commit: file.commit.clone(),
                path: file.path.clone(),
                blob_id: file.blob_id.clone(),
                sha256: sha.clone(),
                line: n,
                text: clean(line, MAX_EXCERPT),
            },
            analyzer: ANALYZER.into(),
        });
    }
    if !seen_section {
        gaps.push(gap(&file.path, None, GapKind::NoCapabilitySection));
    }
    (found, gaps)
}

/// A list item the extractor does not read: indented, `+`, or numbered (`1.` / `1)`).
fn is_other_bullet(line: &str) -> bool {
    let t = line.trim_start();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("+ ")
        || (digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")))
}

/// ATX heading: 1-6 `#` followed by a space or end of line -> (level, text).
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let rest = &line[level..];
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with(' ')))
        .then_some((level, rest))
}

/// Code fence line (up to 3 spaces of indent, then 3+ backticks or tildes)
/// -> (marker, run length, nothing but whitespace after the run).
fn fence(line: &str) -> Option<(u8, usize, bool)> {
    let body = line.trim_start_matches(' ');
    let mark = *body.as_bytes().first()?;
    let run = body.bytes().take_while(|&b| b == mark).count();
    let ok = line.len() - body.len() <= 3 && (mark == b'`' || mark == b'~') && run >= 3;
    // Lazy: `run` is a char boundary only when `mark` is ASCII, i.e. when `ok`.
    ok.then(|| (mark, run, body[run..].trim().is_empty()))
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
