//! Advisory overlap candidates over extracted capabilities (#1038 MVP subset, D49).
//!
//! Pure and deterministic. Nothing here consolidates, retires or decides anything: a candidate is a
//! labelled pointer to compare two cited sides. A shared name alone is never support (D10).
use crate::content::{Candidate, Excerpt};
use crate::Status;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Analyzer identity and version of the matching rules below.
pub const ANALYZER: &str = "overlap/1";
const MIN_SHARED: usize = 2;
const THRESHOLD_PCT: usize = 50;
const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "into", "are", "can", "all", "any", "via",
    "its", "has", "have", "not", "use", "uses", "used", "using", "provides", "support", "supports",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Documented text agrees and both sides are non-planned. Still a candidate, not a duplicate.
    SupportedOverlap,
    /// Documented text agrees but a side is only planned.
    PlannedOverlap,
    /// Same normalized name, not enough text to compare. Unverified.
    UnverifiedNameMatch,
    /// Same normalized name, documented text disagrees. A labelled negative.
    SameNameDifferentFunction,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Planned,
    Stale,
    /// The same contract was read with differing descriptions in one repository.
    Conflicting,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Side {
    pub repository_id: String,
    pub contract: String,
    pub label: String,
    pub status: Status,
    pub flags: Vec<Flag>,
    pub evidence: Excerpt,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Overlap {
    pub kind: Kind,
    pub a: Side,
    pub b: Side,
    /// Token-set similarity of the documented text, 0-100.
    pub similarity_pct: u8,
    pub rationale: String,
    pub missing_comparisons: Vec<String>,
    pub next_action: String,
    pub analyzer: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Overlaps {
    pub items: Vec<Overlap>,
    /// More candidates existed than `max`; the rest are not shown.
    pub truncated: bool,
}

/// Compare candidates from different repositories. The caller must already have removed anything the
/// current grant does not allow (D43). `is_stale` marks evidence older than policy allows.
pub fn compare(
    candidates: &[Candidate],
    is_stale: &dyn Fn(&Candidate) -> bool,
    max: usize,
) -> Overlaps {
    let conflicting = conflicts(candidates);
    let side = |c: &Candidate| {
        let mut flags = Vec::new();
        if c.status == Status::Planned {
            flags.push(Flag::Planned);
        }
        if is_stale(c) {
            flags.push(Flag::Stale);
        }
        if conflicting.contains(&(c.repository_id.as_str(), c.contract.as_str())) {
            flags.push(Flag::Conflicting);
        }
        Side {
            repository_id: c.repository_id.clone(),
            contract: c.contract.clone(),
            label: c.label.clone(),
            status: c.status,
            flags,
            evidence: c.evidence.clone(),
        }
    };
    let mut items = Vec::new();
    for (i, x) in candidates.iter().enumerate() {
        for y in &candidates[i + 1..] {
            if x.repository_id == y.repository_id {
                continue;
            }
            let (a, b) = if (&x.repository_id, &x.contract) <= (&y.repository_id, &y.contract) {
                (x, y)
            } else {
                (y, x)
            };
            if let Some(kind_score) = classify(a, b) {
                items.push(build(kind_score, side(a), side(b)));
            }
        }
    }
    items.sort_by(|p, q| order_key(p).cmp(&order_key(q)));
    items.dedup_by(|p, q| (&p.a, &p.b) == (&q.a, &q.b));
    let truncated = items.len() > max;
    items.truncate(max);
    Overlaps { items, truncated }
}

/// Total order: kind, descending similarity, contracts, repositories, then each side's label and
/// exact evidence, so ties (e.g. one contract described two ways) never fall back to input order.
fn order_key(o: &Overlap) -> impl Ord + '_ {
    (
        (o.kind, 100 - o.similarity_pct),
        (
            &o.a.contract,
            &o.b.contract,
            &o.a.repository_id,
            &o.b.repository_id,
        ),
        (side_key(&o.a), side_key(&o.b)),
    )
}

fn side_key(s: &Side) -> (&str, &str, &str, u32) {
    let e = &s.evidence;
    (&s.label, &e.path, &e.commit, e.line)
}

fn conflicts(cs: &[Candidate]) -> BTreeSet<(&str, &str)> {
    let mut seen: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for c in cs {
        seen.entry((&c.repository_id, &c.contract))
            .or_default()
            .insert(&c.label);
    }
    seen.into_iter()
        .filter(|(_, l)| l.len() > 1)
        .map(|(k, _)| k)
        .collect()
}

fn classify(a: &Candidate, b: &Candidate) -> Option<(Kind, u8)> {
    let same_name = normalize(&a.name) == normalize(&b.name);
    // The extractor sets label = name when no description was written. Only descriptions are
    // compared, so a name alone can never make text agree (D49).
    let described = a.label != a.name && b.label != b.name;
    let pct = if described {
        similarity(&a.label, &b.label)
    } else {
        (0, 0)
    };
    let agrees = pct.0 >= MIN_SHARED && pct.1 >= THRESHOLD_PCT;
    let kind = match (agrees, same_name, described) {
        (true, _, _) if a.status == Status::Planned || b.status == Status::Planned => {
            Kind::PlannedOverlap
        }
        (true, _, _) => Kind::SupportedOverlap,
        (false, true, true) => Kind::SameNameDifferentFunction,
        (false, true, false) => Kind::UnverifiedNameMatch,
        (false, false, _) => return None,
    };
    Some((kind, pct.1 as u8))
}

/// (shared significant words, shared share of the union in percent).
fn similarity(a: &str, b: &str) -> (usize, usize) {
    let (ta, tb) = (tokens(a), tokens(b));
    let shared = ta.intersection(&tb).count();
    let union = ta.union(&tb).count();
    (shared, if union == 0 { 0 } else { shared * 100 / union })
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn tokens(s: &str) -> BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|t| t.chars().count() >= 3 && !STOPWORDS.contains(&t.as_str()))
        .collect()
}

fn build((kind, pct): (Kind, u8), a: Side, b: Side) -> Overlap {
    let (rationale, action) = match kind {
        Kind::SupportedOverlap => (
            format!("Documented descriptions share {pct}% of their significant words."),
            "Read both implementations and compare their contracts before any reuse decision.",
        ),
        Kind::PlannedOverlap => (
            format!("Descriptions agree ({pct}%) but at least one side is only planned, not shown to exist."),
            "Confirm the planned side's status before treating this as overlap.",
        ),
        Kind::UnverifiedNameMatch => (
            "Same name in two repositories; at least one side has no description to compare. A name is not evidence of equivalence."
                .to_string(),
            "Add or read descriptions for both sides, then compare them.",
        ),
        Kind::SameNameDifferentFunction => (
            format!("Same name, but the documented descriptions differ ({pct}% in common)."),
            "Treat as distinct unless the owners say otherwise; no action needed unless naming confuses users.",
        ),
    };
    let mut missing = vec![
        "Behavior not compared: only documentation text was read, no code or tests.".to_string(),
    ];
    for s in [&a, &b] {
        if s.flags.contains(&Flag::Stale) {
            missing.push(format!("Evidence for {} may be stale.", s.contract));
        }
        if s.flags.contains(&Flag::Conflicting) {
            missing.push(format!(
                "{} has conflicting descriptions in {}.",
                s.contract, s.repository_id
            ));
        }
    }
    Overlap {
        kind,
        a,
        b,
        similarity_pct: pct,
        rationale,
        missing_comparisons: missing,
        next_action: action.to_string(),
        analyzer: ANALYZER.to_string(),
    }
}
