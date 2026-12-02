//! Reproducible quality evaluation of overlap candidates against an owner-labelled fixture (#1041).
//!
//! The fixture is plain data an owner can read and correct. The harness reports what it got wrong
//! (false duplicates, misses, undisclosed functionality loss) and how little a small fixture proves;
//! it changes nothing and applies no decision.
use crate::content::{extract, Candidate, ContentFile};
use crate::dossier::{build, OwnerDecision};
use crate::overlap::{compare, Kind, RepoFacts};
use crate::recommendation::recommend;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Analyzer identity of the evaluation rules.
pub const ANALYZER: &str = "evaluation/1";
/// Below this many labels a rate is an anecdote, and the report says so.
pub const MIN_LABELS: usize = 30;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Repo {
    pub repository_id: String,
    pub commit: String,
    pub readme: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Expect {
    /// The two documented capabilities are the same function.
    Overlap,
    /// Parts of one system, to be kept apart.
    Complementary,
    /// Different functions, whatever their names or wording.
    Distinct,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub a: String,
    pub b: String,
    pub expect: Expect,
    /// Contracts the owner says a merge would lose; the recommendation must disclose them.
    #[serde(default)]
    pub expected_loss: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub id: String,
    pub repos: Vec<Repo>,
    #[serde(default)]
    pub facts: Vec<RepoFacts>,
    #[serde(default)]
    pub decisions: Vec<OwnerDecision>,
    pub labels: Vec<Label>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Reported and labelled the same way.
    Retained,
    /// Reported as an overlap that the owner labelled otherwise: a false duplicate.
    RejectedFalseDuplicate,
    /// Labelled an overlap but not reported.
    Missed,
    /// Reported, but not as an overlap: right to withhold a duplicate claim.
    NotClaimed,
}

/// One persisted judgement: what was reported, what the owner said, and whether they agree.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Record {
    pub a: String,
    pub b: String,
    pub expect: Expect,
    pub reported: Option<Kind>,
    pub outcome: Outcome,
    /// Labelled merge losses the recommendation failed to disclose.
    pub undisclosed_loss: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Report {
    pub fixture: String,
    /// SHA-256 of the fixture's canonical JSON: identical data, identical digest.
    pub fixture_sha256: String,
    pub analyzers: Vec<String>,
    pub labels: usize,
    pub true_positives: usize,
    pub false_positives: usize,
    pub missed: usize,
    /// Precision and recall in permille; `None` when the denominator is zero.
    pub precision_permille: Option<u32>,
    pub recall_permille: Option<u32>,
    /// Reported overlaps that no label covers: unreviewed, not counted as errors.
    pub unlabelled_reported: usize,
    pub undisclosed_loss: usize,
    pub confidence_limit: String,
    pub records: Vec<Record>,
}

/// The same pair labelled twice (in either order): scoring it would inflate rates and sample size.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DuplicateLabel(pub String, pub String);

/// Score `f`. Fails closed on a repeated pair label instead of counting it twice.
pub fn evaluate(f: &Fixture) -> Result<Report, DuplicateLabel> {
    let cands: Vec<Candidate> = f
        .repos
        .iter()
        .flat_map(|r| {
            extract(&ContentFile {
                repository_id: r.repository_id.clone(),
                path: "README.md".into(),
                commit: r.commit.clone(),
                blob_id: "fixture".into(),
                text: r.readme.clone(),
            })
            .0
        })
        .collect();
    let items = compare(&cands, &f.facts, &|_| false, usize::MAX).items;
    let key = |a: &str, b: &str| {
        if a <= b {
            (a.to_string(), b.to_string())
        } else {
            (b.to_string(), a.to_string())
        }
    };
    let mut labelled = std::collections::BTreeSet::new();
    let mut records = Vec::new();
    for l in &f.labels {
        if !labelled.insert(key(&l.a, &l.b)) {
            return Err(DuplicateLabel(l.a.clone(), l.b.clone()));
        }
        let item = items
            .iter()
            .find(|o| key(&o.a.contract, &o.b.contract) == key(&l.a, &l.b));
        let claims_overlap =
            item.is_some_and(|o| matches!(o.kind, Kind::SupportedOverlap | Kind::PlannedOverlap));
        let outcome = match (l.expect, claims_overlap) {
            (Expect::Overlap, true) => Outcome::Retained,
            (Expect::Overlap, false) => Outcome::Missed,
            (_, true) => Outcome::RejectedFalseDuplicate,
            (_, false) => Outcome::NotClaimed,
        };
        let undisclosed_loss = match item {
            // Any reported pair has a recommendation to measure; an unreported one has none, so all
            // its expected loss is undisclosed (`reported: None` in the record tells them apart).
            Some(o) => {
                let (ra, rb) = (&o.a.repository_id, &o.b.repository_id);
                let of = |r: &String| -> Vec<Candidate> {
                    cands
                        .iter()
                        .filter(|c| &c.repository_id == r)
                        .cloned()
                        .collect()
                };
                let rec = recommend(&build(o, &of(ra), &of(rb), &f.facts, &f.decisions, &|_| {
                    false
                }));
                l.expected_loss
                    .iter()
                    .filter(|x| !rec.potential_loss.contains(x))
                    .cloned()
                    .collect()
            }
            _ => l.expected_loss.clone(),
        };
        records.push(Record {
            a: l.a.clone(),
            b: l.b.clone(),
            expect: l.expect,
            reported: item.map(|o| o.kind),
            outcome,
            undisclosed_loss,
        });
    }
    let count = |o: Outcome| records.iter().filter(|r| r.outcome == o).count();
    let (tp, fp, fnn) = (
        count(Outcome::Retained),
        count(Outcome::RejectedFalseDuplicate),
        count(Outcome::Missed),
    );
    let unlabelled_reported = items
        .iter()
        .filter(|o| matches!(o.kind, Kind::SupportedOverlap | Kind::PlannedOverlap))
        .filter(|o| !labelled.contains(&key(&o.a.contract, &o.b.contract)))
        .count();
    let permille = |n: usize, d: usize| (d > 0).then(|| (n * 1000 / d) as u32);
    Ok(Report {
        fixture: f.id.clone(),
        fixture_sha256: digest(f),
        analyzers: vec![
            crate::content::ANALYZER.into(),
            crate::overlap::ANALYZER.into(),
            crate::dossier::ANALYZER.into(),
            crate::recommendation::ANALYZER.into(),
            ANALYZER.into(),
        ],
        labels: f.labels.len(),
        true_positives: tp,
        false_positives: fp,
        missed: fnn,
        precision_permille: permille(tp, tp + fp),
        recall_permille: permille(tp, tp + fnn),
        unlabelled_reported,
        undisclosed_loss: records.iter().map(|r| r.undisclosed_loss.len()).sum(),
        confidence_limit: if f.labels.len() < MIN_LABELS {
            format!("{} labels (< {MIN_LABELS}): rates describe this fixture only and estimate nothing about the portfolio.", f.labels.len())
        } else {
            "Rates are measured on the owner's labels; unlabelled reported overlaps are unreviewed."
                .into()
        },
        records,
    })
}

fn digest(f: &Fixture) -> String {
    // serde_json output of derived structs is field-ordered, so equal fixtures hash equally.
    let bytes = serde_json::to_vec(f).unwrap_or_default();
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
