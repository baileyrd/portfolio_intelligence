//! Independent registry-model v2 contract. This is not a v1 snapshot or a source grant.
use crate::{
    source::{SourceKind, SourceMissingness},
    Result, Status,
};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const CONTRACT: &str = "portfolio-registry-model-v2";

// Nullable fields remain required on the wire (serde otherwise defaults missing Options).
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

/// RFC3339 comparison without a local timezone. Nanoseconds are not rounded.
/// Profile: Gregorian years 0001..9999, known offsets, no leap seconds.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Instant {
    seconds: i64,
    fraction: String,
}
impl Instant {
    pub fn parse(s: &str) -> Result<Self> {
        fn number(s: &str) -> Result<i64> {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err("invalid timestamp digits".into());
            }
            Ok(s.parse()?)
        }
        if !s.is_ascii() || s.len() < 20 {
            return Err("invalid RFC3339 timestamp".into());
        }
        let b = s.as_bytes();
        if b[4] != b'-'
            || b[7] != b'-'
            || !matches!(b[10], b'T' | b't')
            || b[13] != b':'
            || b[16] != b':'
        {
            return Err("invalid RFC3339 separators".into());
        }
        let y = number(&s[..4])?;
        let m = number(&s[5..7])?;
        let d = number(&s[8..10])?;
        let h = number(&s[11..13])?;
        let min = number(&s[14..16])?;
        let sec = number(&s[17..19])?;
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let days = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if leap {
                    29
                } else {
                    28
                }
            }
            _ => 0,
        };
        if y == 0 || d < 1 || d > days || h > 23 || min > 59 || sec > 59 {
            return Err("invalid timestamp calendar".into());
        }
        let mut at = 19;
        let mut fraction = String::new();
        if b[at] == b'.' {
            at += 1;
            let start = at;
            while at < b.len() && b[at].is_ascii_digit() {
                at += 1;
            }
            if at == start {
                return Err("empty timestamp fraction".into());
            }
            fraction = s[start..at].trim_end_matches('0').to_string();
        }
        let zone = &s[at..];
        let offset = if zone == "Z" || zone == "z" {
            0
        } else {
            if zone.len() != 6
                || !matches!(zone.as_bytes()[0], b'+' | b'-')
                || zone.as_bytes()[3] != b':'
                || zone == "-00:00"
            {
                return Err("unknown/invalid timestamp offset".into());
            }
            let zh = number(&zone[1..3])?;
            let zm = number(&zone[4..])?;
            if zh > 23 || zm > 59 {
                return Err("invalid timestamp offset".into());
            }
            (zh * 3600 + zm * 60) * if zone.starts_with('-') { -1 } else { 1 }
        };
        // Days before this date, proleptic Gregorian. The absolute epoch is immaterial.
        let before = y - 1;
        let mut day = 365 * before + before / 4 - before / 100 + before / 400 + d - 1;
        for month in 1..m {
            day += match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                _ => {
                    if leap {
                        29
                    } else {
                        28
                    }
                }
            };
        }
        Ok(Self {
            seconds: day * 86400 + h * 3600 + min * 60 + sec - offset,
            fraction,
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Initiative,
    Project,
    Repository,
    Component,
    Implementation,
    Capability,
    Objective,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    pub id: String,
    pub kind: EntityKind,
    pub label: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub source: SourceKind,
    pub scope_id: String,
    pub record_id: String,
    #[serde(deserialize_with = "nullable")]
    pub revision: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub locator: Option<String>,
}
impl SourceRef {
    fn validate(&self) -> Result<()> {
        nonempty(&self.scope_id)?;
        nonempty(&self.record_id)?;
        for v in [&self.revision, &self.locator].into_iter().flatten() {
            nonempty(v)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub id: String,
    pub source: SourceRef,
    pub retrieved_at: String,
    pub recorded_at: String,
    #[serde(deserialize_with = "nullable")]
    pub source_time: Option<String>,
    pub raw_content: String,
    pub sha256: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Observed,
    Inferred,
    OwnerApproved,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Predicate {
    PartOf,
    UsesRepository,
    HasComponent,
    Realizes,
    LocatedIn,
    Provides,
    Pursues,
    CanonicalImplementation,
    Lifecycle,
    Maturity,
    Activity,
    Ownership,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Metadata,
    MeaningfulWork,
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    pub kind: ActivityKind,
    #[serde(deserialize_with = "nullable")]
    pub occurred_at: Option<String>,
    pub description: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ownership {
    pub principal: SourceRef,
    pub role: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EntityValue {
    pub entity_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Value {
    Text(String),
    Entity(EntityValue),
    Activity(Activity),
    Ownership(Ownership),
}
impl Value {
    pub fn entity(&self) -> Option<&str> {
        if let Self::Entity(e) = self {
            Some(&e.entity_id)
        } else {
            None
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub id: String,
    pub subject: String,
    pub predicate: Predicate,
    pub value: Value,
    pub basis: Basis,
    pub content_status: Status,
    pub evidence_ids: Vec<String>,
    pub derived_from: Vec<String>,
    pub analyzer: String,
    #[serde(deserialize_with = "nullable")]
    pub decision_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub valid_from: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub valid_until: Option<String>,
    pub recorded_at: String,
    pub supersedes: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub subject: String,
    pub predicate: Predicate,
    pub selected: String,
    pub context: String,
    pub authorized_by: SourceRef,
    pub authorization_evidence_ids: Vec<String>,
    pub approved_at: String,
    pub recorded_at: String,
    #[serde(deserialize_with = "nullable")]
    pub effective_from: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub effective_until: Option<String>,
    pub supersedes: Vec<String>,
    pub illustrative: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Conflict {
    pub id: String,
    pub claim_ids: Vec<String>,
    pub reason: String,
    #[serde(deserialize_with = "nullable")]
    pub resolution_decision_id: Option<String>,
    pub recorded_at: String,
    pub supersedes: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Missing {
    #[serde(deserialize_with = "nullable")]
    pub subject: Option<String>,
    pub dimension: String,
    pub reason: SourceMissingness,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub contract: String,
    pub illustrative: bool,
    pub registry_id: String,
    pub entities: Vec<Entity>,
    pub evidence: Vec<Evidence>,
    pub claims: Vec<Claim>,
    pub decisions: Vec<Decision>,
    pub conflicts: Vec<Conflict>,
    pub missing: Vec<Missing>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applicability {
    Outside,
    Certain,
    Uncertain,
}
pub fn applicability(
    from: &Option<String>,
    until: &Option<String>,
    at: &Instant,
) -> Result<Applicability> {
    let lo = from.as_deref().map(Instant::parse).transpose()?;
    let hi = until.as_deref().map(Instant::parse).transpose()?;
    Ok(
        if lo.as_ref().is_some_and(|t| at < t) || hi.as_ref().is_some_and(|t| at >= t) {
            Applicability::Outside
        } else if lo.is_none() || hi.is_none() {
            Applicability::Uncertain
        } else {
            Applicability::Certain
        },
    )
}
fn nonempty(s: &str) -> Result<()> {
    if s.trim().is_empty() {
        Err("empty registry value".into())
    } else {
        Ok(())
    }
}
fn ids<'a>(values: impl Iterator<Item = &'a str>) -> Result<HashSet<&'a str>> {
    let mut out = HashSet::new();
    for id in values {
        nonempty(id)?;
        if !out.insert(id) {
            return Err("duplicate registry ID/reference".into());
        }
    }
    Ok(out)
}
fn interval(from: &Option<String>, until: &Option<String>) -> Result<()> {
    let lo = from.as_deref().map(Instant::parse).transpose()?;
    let hi = until.as_deref().map(Instant::parse).transpose()?;
    if matches!((&lo,&hi),(Some(l),Some(h)) if l>=h) {
        return Err("inverted/empty effective interval".into());
    }
    Ok(())
}
fn known(target: &str, by: &str) -> Result<()> {
    if Instant::parse(target)? > Instant::parse(by)? {
        Err("forward knowledge reference".into())
    } else {
        Ok(())
    }
}
fn same_interval(
    a: (&Option<String>, &Option<String>),
    b: (&Option<String>, &Option<String>),
) -> Result<bool> {
    fn parse(v: &Option<String>) -> Result<Option<Instant>> {
        v.as_deref().map(Instant::parse).transpose()
    }
    Ok(parse(a.0)? == parse(b.0)? && parse(a.1)? == parse(b.1)?)
}
fn acyclic(edges: &HashMap<&str, Vec<&str>>) -> Result<()> {
    fn visit<'a>(
        node: &'a str,
        edges: &HashMap<&'a str, Vec<&'a str>>,
        active: &mut HashSet<&'a str>,
        done: &mut HashSet<&'a str>,
    ) -> Result<()> {
        if done.contains(node) {
            return Ok(());
        }
        if !active.insert(node) {
            return Err("registry reference cycle".into());
        }
        if let Some(next) = edges.get(node) {
            for target in next {
                visit(target, edges, active, done)?;
            }
        }
        active.remove(node);
        done.insert(node);
        Ok(())
    }
    let mut done = HashSet::new();
    for node in edges.keys() {
        visit(node, edges, &mut HashSet::new(), &mut done)?;
    }
    Ok(())
}
impl Envelope {
    /// Validates structure, integrity and time; never authenticates an approval or grants access.
    pub fn validate(&self) -> Result<()> {
        if self.contract != CONTRACT {
            return Err("unsupported registry-model contract".into());
        }
        nonempty(&self.registry_id)?;
        ids(self.entities.iter().map(|x| x.id.as_str()))?;
        ids(self.evidence.iter().map(|x| x.id.as_str()))?;
        ids(self.claims.iter().map(|x| x.id.as_str()))?;
        ids(self.decisions.iter().map(|x| x.id.as_str()))?;
        ids(self.conflicts.iter().map(|x| x.id.as_str()))?;
        let entities: HashMap<_, _> = self.entities.iter().map(|e| (e.id.as_str(), e)).collect();
        let evidence: HashMap<_, _> = self.evidence.iter().map(|e| (e.id.as_str(), e)).collect();
        let claims: HashMap<_, _> = self.claims.iter().map(|e| (e.id.as_str(), e)).collect();
        let decisions: HashMap<_, _> = self.decisions.iter().map(|e| (e.id.as_str(), e)).collect();
        let conflicts: HashMap<_, _> = self.conflicts.iter().map(|e| (e.id.as_str(), e)).collect();
        for e in &self.entities {
            nonempty(&e.label)?;
        }
        for e in &self.evidence {
            e.source.validate()?;
            nonempty(&e.raw_content)?;
            if format!("{:x}", Sha256::digest(e.raw_content.as_bytes())) != e.sha256 {
                return Err("registry evidence digest mismatch".into());
            }
            known(&e.retrieved_at, &e.recorded_at)?;
            if let Some(t) = &e.source_time {
                Instant::parse(t)?;
            }
        }
        for c in &self.claims {
            let subject = entities
                .get(c.subject.as_str())
                .ok_or("unknown claim subject")?
                .kind;
            nonempty(&c.analyzer)?;
            interval(&c.valid_from, &c.valid_until)?;
            Instant::parse(&c.recorded_at)?;
            if ids(c.evidence_ids.iter().map(String::as_str))?.is_empty() {
                return Err("claim without evidence".into());
            }
            ids(c.derived_from.iter().map(String::as_str))?;
            ids(c.supersedes.iter().map(String::as_str))?;
            for id in &c.evidence_ids {
                known(
                    &evidence
                        .get(id.as_str())
                        .ok_or("unknown evidence")?
                        .recorded_at,
                    &c.recorded_at,
                )?;
            }
            for id in c.derived_from.iter().chain(&c.supersedes) {
                known(
                    &claims
                        .get(id.as_str())
                        .ok_or("unknown claim reference")?
                        .recorded_at,
                    &c.recorded_at,
                )?;
            }
            for id in &c.supersedes {
                let old = claims[id.as_str()];
                if old.subject != c.subject
                    || old.predicate != c.predicate
                    || old.content_status != c.content_status
                {
                    return Err("unrelated claim supersession".into());
                }
            }
            if (c.basis == Basis::Inferred) == c.derived_from.is_empty()
                || (c.basis == Basis::OwnerApproved) != c.decision_id.is_some()
            {
                return Err("invalid claim epistemic basis".into());
            }
            use EntityKind::*;
            use Predicate::*;
            match c.predicate {
                Lifecycle => {
                    if !matches!(&c.value,Value::Text(v) if ["unknown","active","dormant","blocked","completed","superseded"].contains(&v.as_str()))
                    {
                        return Err("invalid lifecycle".into());
                    }
                }
                Maturity => {
                    if !matches!(&c.value,Value::Text(v) if ["unknown","idea","research","prototype","usable","production","retired"].contains(&v.as_str()))
                    {
                        return Err("invalid maturity".into());
                    }
                }
                Activity => {
                    if let Value::Activity(v) = &c.value {
                        nonempty(&v.description)?;
                        if let Some(t) = &v.occurred_at {
                            Instant::parse(t)?;
                        }
                    } else {
                        return Err("invalid activity".into());
                    }
                }
                Ownership => {
                    if let Value::Ownership(v) = &c.value {
                        v.principal.validate()?;
                        nonempty(&v.role)?;
                    } else {
                        return Err("invalid ownership".into());
                    }
                }
                p => {
                    let target = entities
                        .get(c.value.entity().ok_or("relation requires entity value")?)
                        .ok_or("unknown relation endpoint")?
                        .kind;
                    let allowed = match p {
                        PartOf => matches!(
                            (subject, target),
                            (Initiative, Initiative)
                                | (Project, Initiative | Project)
                                | (Component, Project | Component)
                        ),
                        UsesRepository => (subject, target) == (Project, Repository),
                        HasComponent => (subject, target) == (Project, Component),
                        Realizes => (subject, target) == (Implementation, Component),
                        LocatedIn => {
                            matches!(subject, Component | Implementation) && target == Repository
                        }
                        Provides => (subject, target) == (Implementation, Capability),
                        Pursues => matches!(subject, Initiative | Project) && target == Objective,
                        CanonicalImplementation => {
                            (subject, target) == (Capability, Implementation)
                        }
                        _ => false,
                    };
                    if !allowed {
                        return Err("invalid relation endpoint kinds".into());
                    }
                }
            }
            if c.predicate == CanonicalImplementation {
                if c.basis != Basis::OwnerApproved || c.content_status != Status::Observed {
                    return Err("canonical claim requires external approval".into());
                }
                let d = decisions
                    .get(c.decision_id.as_deref().ok_or("missing decision")?)
                    .ok_or("unknown decision")?;
                known(&d.recorded_at, &c.recorded_at)?;
                if d.subject != c.subject
                    || d.predicate != c.predicate
                    || Some(d.selected.as_str()) != c.value.entity()
                    || !same_interval(
                        (&c.valid_from, &c.valid_until),
                        (&d.effective_from, &d.effective_until),
                    )?
                {
                    return Err("canonical claim/decision mismatch".into());
                }
                for id in &c.supersedes {
                    let old = claims[id.as_str()];
                    let previous = decisions
                        .get(
                            old.decision_id
                                .as_deref()
                                .ok_or("canonical predecessor lacks decision")?,
                        )
                        .ok_or("unknown predecessor decision")?;
                    if previous.context != d.context {
                        return Err("canonical supersession across contexts".into());
                    }
                    if !d.supersedes.contains(&previous.id) {
                        return Err("canonical claim supersession lacks decision lineage".into());
                    }
                }
            } else if c.basis == Basis::OwnerApproved {
                return Err("unsupported canonical classification/retirement decision".into());
            }
        }
        for d in &self.decisions {
            if d.predicate != Predicate::CanonicalImplementation
                || entities.get(d.subject.as_str()).map(|e| e.kind) != Some(EntityKind::Capability)
                || entities.get(d.selected.as_str()).map(|e| e.kind)
                    != Some(EntityKind::Implementation)
            {
                return Err("unsupported decision".into());
            }
            if d.illustrative != self.illustrative {
                return Err("mixed illustrative authority".into());
            }
            nonempty(&d.context)?;
            d.authorized_by.validate()?;
            interval(&d.effective_from, &d.effective_until)?;
            known(&d.approved_at, &d.recorded_at)?;
            if ids(d.authorization_evidence_ids.iter().map(String::as_str))?.is_empty() {
                return Err("decision without authorization evidence".into());
            }
            ids(d.supersedes.iter().map(String::as_str))?;
            for id in &d.authorization_evidence_ids {
                known(
                    &evidence
                        .get(id.as_str())
                        .ok_or("unknown authorization evidence")?
                        .recorded_at,
                    &d.recorded_at,
                )?;
            }
            for id in &d.supersedes {
                let old = decisions
                    .get(id.as_str())
                    .ok_or("unknown decision predecessor")?;
                known(&old.recorded_at, &d.recorded_at)?;
                if (old.subject.as_str(), old.predicate, old.context.as_str())
                    != (d.subject.as_str(), d.predicate, d.context.as_str())
                {
                    return Err("unrelated decision supersession".into());
                }
            }
            let support = self.claims.iter().any(|c| {
                c.subject == d.selected
                    && c.predicate == Predicate::Provides
                    && c.value.entity() == Some(d.subject.as_str())
                    && c.content_status == Status::Observed
                    && known(&c.recorded_at, &d.recorded_at).is_ok()
            });
            if !support {
                return Err("no knowledge-visible implemented support for decision".into());
            }
        }
        for c in &self.conflicts {
            if ids(c.claim_ids.iter().map(String::as_str))?.len() < 2 {
                return Err("conflict needs distinct claims".into());
            }
            nonempty(&c.reason)?;
            Instant::parse(&c.recorded_at)?;
            ids(c.supersedes.iter().map(String::as_str))?;
            for id in &c.claim_ids {
                known(
                    &claims
                        .get(id.as_str())
                        .ok_or("unknown conflicting claim")?
                        .recorded_at,
                    &c.recorded_at,
                )?;
            }
            let first = claims[c.claim_ids[0].as_str()];
            if c.claim_ids.iter().any(|id| {
                let a = claims[id.as_str()];
                a.subject != first.subject
                    || a.predicate != first.predicate
                    || a.content_status != first.content_status
            }) {
                return Err("unrelated conflict claims".into());
            }
            for id in &c.supersedes {
                let old = conflicts
                    .get(id.as_str())
                    .ok_or("unknown conflict predecessor")?;
                known(&old.recorded_at, &c.recorded_at)?;
                if old.claim_ids.iter().collect::<HashSet<_>>() != c.claim_ids.iter().collect() {
                    return Err("unrelated conflict lineage".into());
                }
            }
            if let Some(id) = &c.resolution_decision_id {
                let d = decisions
                    .get(id.as_str())
                    .ok_or("unknown resolution decision")?;
                known(&d.recorded_at, &c.recorded_at)?;
                for cid in &c.claim_ids {
                    let claim = claims[cid.as_str()];
                    let original = decisions
                        .get(
                            claim
                                .decision_id
                                .as_deref()
                                .ok_or("resolution of noncanonical conflict")?,
                        )
                        .ok_or("unknown claim decision")?;
                    if claim.subject != d.subject
                        || claim.predicate != d.predicate
                        || original.context != d.context
                    {
                        return Err("unrelated resolution".into());
                    }
                }
                if !self.claims.iter().any(|x| {
                    x.decision_id.as_ref() == Some(id)
                        && known(&x.recorded_at, &c.recorded_at).is_ok()
                }) {
                    return Err("resolution lacks visible canonical claim".into());
                }
            }
        }
        for m in &self.missing {
            nonempty(&m.dimension)?;
            if m.subject
                .as_ref()
                .is_some_and(|id| !entities.contains_key(id.as_str()))
            {
                return Err("unknown missingness subject".into());
            }
        }
        for field in [false, true] {
            acyclic(
                &self
                    .claims
                    .iter()
                    .map(|c| {
                        (
                            c.id.as_str(),
                            if field {
                                &c.supersedes
                            } else {
                                &c.derived_from
                            }
                            .iter()
                            .map(String::as_str)
                            .collect(),
                        )
                    })
                    .collect(),
            )?;
        }
        acyclic(
            &self
                .decisions
                .iter()
                .map(|d| {
                    (
                        d.id.as_str(),
                        d.supersedes.iter().map(String::as_str).collect(),
                    )
                })
                .collect(),
        )?;
        acyclic(
            &self
                .conflicts
                .iter()
                .map(|d| {
                    (
                        d.id.as_str(),
                        d.supersedes.iter().map(String::as_str).collect(),
                    )
                })
                .collect(),
        )?;
        self.validate_hierarchy()?;
        Ok(())
    }
    fn validate_hierarchy(&self) -> Result<()> {
        // Reject any potential cycle whose edge intervals have a common instant.
        // Unknown bounds are conservative, never assumed disjoint. Planned and observed DAGs are separate.
        fn walk<'a>(
            node: &str,
            edges: &[&'a Claim],
            path: &mut HashSet<&'a str>,
            lo: Option<Instant>,
            hi: Option<Instant>,
        ) -> Result<()> {
            for c in edges.iter().filter(|c| c.subject == node) {
                let lower = c.valid_from.as_deref().map(Instant::parse).transpose()?;
                let upper = c.valid_until.as_deref().map(Instant::parse).transpose()?;
                let l = lo.clone().into_iter().chain(lower).max();
                let h = hi.clone().into_iter().chain(upper).min();
                if matches!((&l,&h),(Some(a),Some(b)) if a>=b) {
                    continue;
                }
                let target = c.value.entity().ok_or("invalid hierarchy")?;
                if !path.insert(target) {
                    return Err("temporal hierarchy cycle".into());
                }
                walk(target, edges, path, l, h)?;
                path.remove(target);
            }
            Ok(())
        }
        for status in [Status::Observed, Status::Planned] {
            let edges: Vec<_> = self
                .claims
                .iter()
                .filter(|c| c.predicate == Predicate::PartOf && c.content_status == status)
                .collect();
            for c in &edges {
                let mut path = HashSet::from([c.subject.as_str()]);
                walk(&c.subject, &edges, &mut path, None, None)?;
            }
        }
        Ok(())
    }
    /// Full append-only successor, suitable for validation before an eventual transactional store.
    /// No authority is implied; application acceptance still checks grants and approvals.
    pub fn validate_successor(&self, next: &Self) -> Result<()> {
        self.validate()?;
        next.validate()?;
        if self.registry_id != next.registry_id || self.illustrative != next.illustrative {
            return Err("registry identity changed".into());
        }
        let watermark = self
            .evidence
            .iter()
            .map(|x| x.recorded_at.as_str())
            .chain(self.claims.iter().map(|x| x.recorded_at.as_str()))
            .chain(self.decisions.iter().map(|x| x.recorded_at.as_str()))
            .chain(self.conflicts.iter().map(|x| x.recorded_at.as_str()))
            .map(Instant::parse)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .max();
        macro_rules! new_times {
            ($field:ident) => {
                for added in next
                    .$field
                    .iter()
                    .filter(|x| !self.$field.iter().any(|old| old.id == x.id))
                {
                    if watermark.as_ref().is_some_and(|t| {
                        Instant::parse(&added.recorded_at).is_ok_and(|at| at <= *t)
                    }) {
                        return Err("new batch backdates local knowledge".into());
                    }
                }
            };
        }
        new_times!(evidence);
        new_times!(claims);
        new_times!(decisions);
        new_times!(conflicts);
        for old in &self.entities {
            if !next
                .entities
                .iter()
                .any(|e| e.id == old.id && e.kind == old.kind)
            {
                return Err("entity deleted or kind changed".into());
            }
        }
        macro_rules! preserve {
            ($field:ident) => {
                for old in &self.$field {
                    if !next.$field.contains(old) {
                        return Err(concat!("append-only ", stringify!($field), " changed").into());
                    }
                }
            };
        }
        preserve!(evidence);
        preserve!(claims);
        preserve!(decisions);
        preserve!(conflicts);
        preserve!(missing);
        Ok(())
    }
}
