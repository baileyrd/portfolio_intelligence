//! Advisory overlap candidates over extracted capabilities (#1038, D49; dependency and structure support).
//!
//! Pure and deterministic. Nothing here consolidates, retires or decides anything: a candidate is a
//! labelled pointer to compare two cited sides. A shared name alone is never support (D10).
use crate::content::{Candidate, Excerpt};
use crate::Status;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Analyzer identity and version of the matching rules below.
pub const ANALYZER: &str = "overlap/3";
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
    /// Related wording, texts do not agree, and one repository declares a dependency on a package
    /// the other provides: possibly parts of one system, not duplicates. Needs [`RepoFacts`].
    Complementary,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Planned,
    Stale,
    /// The same contract was read with differing descriptions in one repository.
    Conflicting,
}

/// Revision-pinned, repository-level facts besides documented capabilities. Supplied by the caller
/// (no extractor yet, #1029/#1030); a repository without facts is reported as a missing comparison.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepoFacts {
    pub repository_id: String,
    pub commit: String,
    /// Package names this repository publishes.
    pub packages: BTreeSet<String>,
    /// Package names this repository declares as dependencies.
    pub dependencies: BTreeSet<String>,
    /// Source-structure paths (for example top-level directories or module files).
    pub paths: BTreeSet<String>,
}

/// Dependency or structure evidence attached to a pair. Support annotates; it never changes a
/// kind to equivalence, and dependency or name similarity alone is never functional equivalence.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Support {
    pub shared_dependencies: Vec<String>,
    pub shared_paths: Vec<String>,
    /// `consumer` declares `package`, which `provider` publishes.
    pub link: Option<Link>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Link {
    pub consumer: String,
    pub provider: String,
    pub package: String,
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
    pub support: Support,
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
/// current grant does not allow, facts included (D43). Facts are optional; the first per repository wins. `is_stale` marks evidence older than policy allows.
pub fn compare(
    candidates: &[Candidate],
    facts: &[RepoFacts],
    is_stale: &dyn Fn(&Candidate) -> bool,
    max: usize,
) -> Overlaps {
    let conflicting = conflicts(candidates);
    let facts = Facts::new(facts);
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
    // Saturating: `max` is caller input and may be `usize::MAX` ("no limit").
    let keep = max.saturating_add(1);
    let mut items = Vec::new();
    for (i, j) in PairIndex::new(candidates, &facts).pairs() {
        let (x, y) = (&candidates[i], &candidates[j]);
        if x.repository_id == y.repository_id {
            continue;
        }
        let (a, b) = if (&x.repository_id, &x.contract) <= (&y.repository_id, &y.contract) {
            (x, y)
        } else {
            (y, x)
        };
        let link = facts.link(a, b);
        if let Some(kind_score) = classify(a, b, link.is_some()) {
            items.push(build(
                kind_score,
                side(a),
                side(b),
                support(&facts, a, b, link),
                &facts,
            ));
            if items.len() > keep.saturating_mul(2) {
                settle(&mut items, keep);
            }
        }
    }
    settle(&mut items, keep);
    let truncated = items.len() > max;
    items.truncate(max);
    Overlaps { items, truncated }
}

/// Sort into the total order, drop duplicate pairs and keep the first `keep`. Truncating a total
/// order early cannot change the final prefix, so memory stays O(max) with identical output.
fn settle(items: &mut Vec<Overlap>, keep: usize) {
    items.sort_by(|p, q| order_key(p).cmp(&order_key(q)));
    items.dedup_by(|p, q| (&p.a, &p.b) == (&q.a, &q.b));
    items.truncate(keep);
}

/// Inverted indexes that restrict comparison to pairs that can match: a shared non-empty
/// normalized name, at least `MIN_SHARED` shared significant words, or one shared word between
/// repositories linked by a declared dependency. Superset of `classify`'s
/// matches, so results are unchanged; unrelated candidates are never compared.
struct PairIndex<'a> {
    names: Vec<String>,
    cands: &'a [Candidate],
    facts: &'a Facts,
    tokens: Vec<BTreeSet<String>>,
    by_name: BTreeMap<String, Vec<usize>>,
    by_token: BTreeMap<String, Vec<usize>>,
}

impl<'a> PairIndex<'a> {
    fn new(cs: &'a [Candidate], facts: &'a Facts) -> Self {
        let names: Vec<String> = cs.iter().map(|c| normalize(&c.name)).collect();
        let tokens: Vec<BTreeSet<String>> = cs.iter().map(|c| tokens(&c.label)).collect();
        let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut by_token: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for i in 0..cs.len() {
            if !names[i].is_empty() {
                by_name.entry(names[i].clone()).or_default().push(i);
            }
            for t in &tokens[i] {
                by_token.entry(t.clone()).or_default().push(i);
            }
        }
        Self {
            names,
            cands: cs,
            facts,
            tokens,
            by_name,
            by_token,
        }
    }

    /// Possibly-matching index pairs `(i, j)` with `i < j`, one `i` at a time.
    fn pairs(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..self.names.len()).flat_map(move |i| {
            let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
            for t in &self.tokens[i] {
                for &j in self.by_token[t].iter().filter(|&&j| j > i) {
                    *shared.entry(j).or_default() += 1;
                }
            }
            let mut js: BTreeSet<usize> = shared
                .into_iter()
                .filter(|&(j, n)| {
                    n >= MIN_SHARED
                        || (n >= 1 && self.facts.link(&self.cands[i], &self.cands[j]).is_some())
                })
                .map(|(j, _)| j)
                .collect();
            if let Some(peers) = self.by_name.get(&self.names[i]) {
                js.extend(peers.iter().filter(|&&j| j > i));
            }
            js.into_iter().map(move |j| (i, j))
        })
    }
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

fn classify(a: &Candidate, b: &Candidate, linked: bool) -> Option<(Kind, u8)> {
    // Ids that normalize to nothing (e.g. `-`, `_`) carry no name, so they never match by name.
    let name = normalize(&a.name);
    let same_name = !name.is_empty() && name == normalize(&b.name);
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
        (false, false, true) if linked && pct.0 >= 1 => Kind::Complementary,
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

fn build((kind, pct): (Kind, u8), a: Side, b: Side, support: Support, facts: &Facts) -> Overlap {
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
        Kind::Complementary => (
            match &support.link {
                Some(l) => format!(
                    "Related wording ({pct}% in common) and {} declares dependency {} provided by {}; possibly parts of one system.",
                    l.consumer, l.package, l.provider
                ),
                None => format!("Related wording ({pct}% in common) and a declared dependency link."),
            },
            "Compare how the consumer uses the provider before any reuse decision; they may need to stay separate.",
        ),
    };
    let mut missing = vec![
        "Behavior not compared: only documentation text was read, no code or tests.".to_string(),
    ];
    for s in [&a, &b] {
        if facts.at(&s.repository_id, &s.evidence.commit).is_none() {
            missing.push(if facts.has(&s.repository_id) {
                format!(
                    "Dependency facts for {} are not pinned to the revision of its capability evidence ({}).",
                    s.repository_id, s.evidence.commit
                )
            } else {
                format!(
                    "Dependencies and source structure not available for {}.",
                    s.repository_id
                )
            });
        }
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
        support,
        rationale,
        missing_comparisons: missing,
        next_action: action.to_string(),
        analyzer: ANALYZER.to_string(),
    }
}

/// Repository facts by exact revision. Entries for the same repository and commit are merged by union
/// (order-independent); entries for different commits are never combined, so evidence is only ever
/// used with the revision that contained it. Blank names carry no information and are dropped.
struct Facts(BTreeMap<(String, String), RepoFacts>);

impl Facts {
    fn new(all: &[RepoFacts]) -> Self {
        let named = |s: &BTreeSet<String>| -> BTreeSet<String> {
            s.iter().filter(|x| !x.trim().is_empty()).cloned().collect()
        };
        let mut m: BTreeMap<(String, String), RepoFacts> = BTreeMap::new();
        for f in all {
            let e = m
                .entry((f.repository_id.clone(), f.commit.clone()))
                .or_insert_with(|| RepoFacts {
                    repository_id: f.repository_id.clone(),
                    commit: f.commit.clone(),
                    ..RepoFacts::default()
                });
            e.packages.extend(named(&f.packages));
            e.dependencies.extend(named(&f.dependencies));
            e.paths.extend(named(&f.paths));
        }
        Self(m)
    }

    /// Facts pinned to exactly this revision.
    fn at(&self, repo: &str, commit: &str) -> Option<&RepoFacts> {
        self.0.get(&(repo.to_string(), commit.to_string()))
    }

    /// Whether any revision of this repository has facts.
    fn has(&self, repo: &str) -> bool {
        self.0.keys().any(|(r, _)| r == repo)
    }

    fn of(&self, c: &Candidate) -> Option<&RepoFacts> {
        self.at(&c.repository_id, &c.evidence.commit)
    }

    /// A declared dependency from one repository on a package the other publishes, using only facts
    /// pinned to each side's own evidence revision.
    fn link(&self, x: &Candidate, y: &Candidate) -> Option<Link> {
        let (fx, fy) = (self.of(x)?, self.of(y)?);
        let one = |c: &RepoFacts, p: &RepoFacts| {
            c.dependencies
                .intersection(&p.packages)
                .next()
                .map(|pkg| Link {
                    consumer: c.repository_id.clone(),
                    provider: p.repository_id.clone(),
                    package: pkg.clone(),
                })
        };
        one(fx, fy).or_else(|| one(fy, fx))
    }
}

fn support(facts: &Facts, a: &Candidate, b: &Candidate, link: Option<Link>) -> Support {
    let (Some(fa), Some(fb)) = (facts.of(a), facts.of(b)) else {
        return Support::default();
    };
    Support {
        shared_dependencies: fa
            .dependencies
            .intersection(&fb.dependencies)
            .cloned()
            .collect(),
        shared_paths: fa.paths.intersection(&fb.paths).cloned().collect(),
        link,
    }
}
