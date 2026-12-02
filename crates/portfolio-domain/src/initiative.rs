//! Reviewable initiative and decision candidates (#1036, M4.4).
//!
//! A candidate is an `inferred` reading of imported text or memory, with its exact quote and
//! locator. Nothing here creates, classifies, merges or retires a project: every output is advice
//! for a human reviewer (D1, D9, D10). Source text is untrusted evidence (D11).
use crate::memory::Writer;
use serde::{Deserialize, Serialize};

pub const ANALYZER: &str = "initiative-candidates/1";
const MAX_TITLE: usize = 120;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Project,
    Idea,
    Requirement,
    Decision,
    Research,
}

/// Who stands behind the words. `OwnerStated` is what a human wrote as a decision; it is never
/// owner *approval*, which only an explicit approval record can be.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    OwnerStated,
    UserStatement,
    Proposal,
    Unattributed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// Same normalized name seen more than once; listed, never merged.
    Repeated,
    /// A memory marked conflicting with another active memory.
    Conflicting,
    Superseded,
    /// The cited memory's validity window had elapsed when it was retrieved.
    Expired,
    /// The cited memory is dormant (it was requested explicitly).
    Dormant,
    /// The service reported a memory status this analyzer does not know; never treated as active.
    UnknownStatus,
    /// Only proposals back it: nothing shows it was ever established.
    NeverEstablished,
    /// The same name is attributed to more than one stance.
    AmbiguousOwnership,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "origin", rename_all = "snake_case")]
pub enum Origin {
    Knowledge {
        scope_id: String,
        source_id: String,
        sha256: String,
        locator: String,
    },
    Memory {
        scope_id: String,
        memory_id: String,
        revision: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Candidate {
    /// Deterministic: hash of analyzer, origin, kind and quote.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    /// The exact source line.
    pub quote: String,
    pub stance: Stance,
    pub origin: Origin,
    /// Existing registry ids whose name equals this candidate's name; links only.
    pub linked_ids: Vec<String>,
    pub flags: Vec<Flag>,
    pub analyzer: String,
}

/// Every candidate id sharing one normalized name and kind. Informational; no merge is implied.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Group {
    pub kind: Kind,
    pub normalized_name: String,
    pub candidate_ids: Vec<String>,
}

pub fn stance_of_writer(w: Writer, decision_kind: bool) -> Stance {
    match (w, decision_kind) {
        (Writer::Human, true) => Stance::OwnerStated,
        (Writer::Human, false) => Stance::UserStatement,
        (Writer::Model, _) => Stance::Proposal,
        _ => Stance::Unattributed,
    }
}

/// Classify one line by explicit cue; first match in priority order wins. No cue, no candidate.
pub fn cue(line: &str) -> Option<(Kind, String)> {
    let lower = line.to_lowercase();
    let prefixed = |p: &str| {
        lower
            .strip_prefix(p)
            .map(|_| line[p.len()..].trim().to_string())
    };
    let table: [(Kind, &[&str], &[&str]); 5] = [
        (
            Kind::Decision,
            &["decision:"],
            &["we decided", "i decided", "decided to"],
        ),
        (Kind::Requirement, &["requirement:"], &[" must "]),
        (
            Kind::Research,
            &["research:"],
            &["need to investigate", "worth investigating"],
        ),
        (Kind::Project, &["project:"], &["new project"]),
        (Kind::Idea, &["idea:"], &["what if", "should we", "let's"]),
    ];
    for (kind, prefixes, contains) in table {
        if let Some(name) = prefixes.iter().find_map(|p| prefixed(p)) {
            return Some((kind, clip(&name)));
        }
        if contains.iter().any(|c| lower.contains(c)) {
            return Some((kind, clip(line.trim())));
        }
    }
    None
}

fn clip(s: &str) -> String {
    s.chars()
        .take(MAX_TITLE)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Lowercase alphanumeric words joined by single spaces.
pub fn normalize(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}
