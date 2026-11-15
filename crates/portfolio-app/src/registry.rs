//! In-memory, read-only registry acceptance and temporal views. No source mutations or storage.
use portfolio_domain::{registry::*, Result, Status};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// Implementations must consult the effective grant on each call, including cached/derived data.
/// A scope identifier in a payload is never a grant.
pub trait RegistryAccess {
    fn can_read(&self, source: &SourceRef) -> bool;
}
/// Independent trusted boundary. Verify the exact registry, principal, choice, context,
/// approval/effective times, explicit supersession lineage and immutable authorization evidence.
/// Never trust a boolean or replacement edge in input.
/// No live authority verifier is shipped by this slice; absent verification fails closed.
pub trait DecisionAuthority {
    fn verify(&self, registry_id: &str, decision: &Decision, evidence: &[&Evidence]) -> bool;
}
pub struct NoAuthority;
impl DecisionAuthority for NoAuthority {
    fn verify(&self, _: &str, _: &Decision, _: &[&Evidence]) -> bool {
        false
    }
}

/// Head identity of `envelope`; see [`RegistryModel::digest`].
pub fn envelope_digest(envelope: &Envelope) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(envelope)?)
    ))
}

/// Accepted model is immutable. Appending requires revalidation and cannot edit old records.
#[derive(Clone)]
pub struct RegistryModel {
    envelope: Envelope,
}
impl std::fmt::Debug for RegistryModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A query snapshot may hold sources outside the current grant. Formatting
        // must not become a raw evidence read or expose even hidden identifiers.
        f.debug_struct("RegistryModel").finish_non_exhaustive()
    }
}
impl RegistryModel {
    /// Restore structurally valid local evidence for read-only queries. This grants no
    /// access or authority: every view/query must recheck both current trust ports.
    /// Unlike publication, partial visibility is permitted; raw envelope stays private.
    pub fn query_snapshot(envelope: Envelope) -> Result<Self> {
        envelope.validate()?;
        if envelope.illustrative {
            return Err("illustrative registry is not production authority".into());
        }
        Ok(Self { envelope })
    }

    /// Identity of this exact registry head: SHA-256 of the canonical serialization. Equal for
    /// an envelope and the model restored from its published bytes.
    pub fn digest(&self) -> Result<String> {
        envelope_digest(&self.envelope)
    }

    pub fn discover(envelope: Envelope, access: &impl RegistryAccess) -> Result<Self> {
        if !envelope.decisions.is_empty()
            || envelope
                .claims
                .iter()
                .any(|c| c.basis == Basis::OwnerApproved)
        {
            return Err("discovery cannot exercise decision authority".into());
        }
        Self::record_authorized(envelope, access, &NoAuthority)
    }
    pub fn record_authorized(
        envelope: Envelope,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Self> {
        envelope.validate()?;
        if envelope.illustrative {
            return Err("illustrative registry is not production authority".into());
        }
        for e in &envelope.evidence {
            if !access.can_read(&e.source) {
                return Err("evidence outside effective grant".into());
            }
        }
        for c in &envelope.claims {
            if let Value::Ownership(v) = &c.value {
                if !access.can_read(&v.principal) {
                    return Err("ownership principal outside effective grant".into());
                }
            }
        }
        for d in &envelope.decisions {
            let evidence = envelope
                .evidence
                .iter()
                .filter(|e| d.authorization_evidence_ids.contains(&e.id))
                .collect::<Vec<_>>();
            if d.illustrative
                || !access.can_read(&d.authorized_by)
                || !authority.verify(&envelope.registry_id, d, &evidence)
            {
                return Err("missing or wrong-scope decision authorization".into());
            }
        }
        Ok(Self { envelope })
    }
    pub fn append_discovery(
        &self,
        next: Envelope,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Self> {
        self.envelope.validate_successor(&next)?;
        if next.decisions != self.envelope.decisions
            || next
                .claims
                .iter()
                .any(|c| c.basis == Basis::OwnerApproved && !self.envelope.claims.contains(c))
        {
            return Err("discovery cannot append approvals".into());
        }
        Self::record_authorized(next, access, authority)
    }
    pub fn append_authorized(
        &self,
        next: Envelope,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Self> {
        self.envelope.validate_successor(&next)?;
        Self::record_authorized(next, access, authority)
    }
    pub fn view<'a>(
        &'a self,
        knowledge: &str,
        effective: &str,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<RegistryView<'a>> {
        let k = Instant::parse(knowledge)?;
        let e = Instant::parse(effective)?;
        let by_k = |t: &str| Instant::parse(t).is_ok_and(|t| t <= k);
        let env = &self.envelope;
        let evidence: Vec<_> = env
            .evidence
            .iter()
            .filter(|x| by_k(&x.recorded_at) && access.can_read(&x.source))
            .collect();
        let evidence_ids: HashSet<_> = evidence.iter().map(|x| x.id.as_str()).collect();
        let mut claim_ids = HashSet::new();
        let mut decision_ids = HashSet::new();
        let mut conflict_ids = HashSet::new();
        // Fixed point is fail closed even for mutually dependent records. No hidden reference leaks.
        loop {
            let before = (claim_ids.len(), decision_ids.len(), conflict_ids.len());
            for d in &env.decisions {
                if by_k(&d.recorded_at)
                    && !d.illustrative
                    && access.can_read(&d.authorized_by)
                    && d.authorization_evidence_ids
                        .iter()
                        .all(|id| evidence_ids.contains(id.as_str()))
                    && d.supersedes
                        .iter()
                        .all(|id| decision_ids.contains(id.as_str()))
                    && env.claims.iter().any(|c| {
                        claim_ids.contains(c.id.as_str())
                            && c.subject == d.selected
                            && c.predicate == Predicate::Provides
                            && c.content_status == Status::Observed
                            && c.value.entity() == Some(d.subject.as_str())
                    })
                {
                    let ev = evidence
                        .iter()
                        .copied()
                        .filter(|x| d.authorization_evidence_ids.contains(&x.id))
                        .collect::<Vec<_>>();
                    if authority.verify(&env.registry_id, d, &ev) {
                        decision_ids.insert(d.id.as_str());
                    }
                }
            }
            for c in &env.claims {
                if by_k(&c.recorded_at)
                    && c.evidence_ids
                        .iter()
                        .all(|id| evidence_ids.contains(id.as_str()))
                    && c.derived_from
                        .iter()
                        .chain(&c.supersedes)
                        .all(|id| claim_ids.contains(id.as_str()))
                    && c.decision_id
                        .as_deref()
                        .is_none_or(|id| decision_ids.contains(id))
                    && match &c.value {
                        Value::Ownership(v) => access.can_read(&v.principal),
                        _ => true,
                    }
                {
                    claim_ids.insert(c.id.as_str());
                }
            }
            for c in &env.conflicts {
                if by_k(&c.recorded_at)
                    && c.claim_ids.iter().all(|id| claim_ids.contains(id.as_str()))
                    && c.supersedes
                        .iter()
                        .all(|id| conflict_ids.contains(id.as_str()))
                    && c.resolution_decision_id
                        .as_deref()
                        .is_none_or(|id| decision_ids.contains(id))
                {
                    conflict_ids.insert(c.id.as_str());
                }
            }
            if before == (claim_ids.len(), decision_ids.len(), conflict_ids.len()) {
                break;
            }
        }
        let visible_claims: Vec<_> = env
            .claims
            .iter()
            .filter(|c| claim_ids.contains(c.id.as_str()))
            .collect();
        let decision_visible = |id: &str| decision_ids.contains(id);
        let visible_decisions: Vec<_> = env
            .decisions
            .iter()
            .filter(|d| decision_visible(&d.id))
            .collect();
        let mut claims = visible_claims
            .iter()
            .map(|c| {
                Ok(ClaimView {
                    claim: c,
                    applicability: applicability(&c.valid_from, &c.valid_until, &e)?,
                    selection: Selection::Candidate,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        mark_supersession(&mut claims, &visible_decisions);
        for i in 0..claims.len() {
            if let Some(id) = &claims[i].claim.decision_id {
                let d = env
                    .decisions
                    .iter()
                    .find(|d| &d.id == id)
                    .ok_or("decision absent")?;
                let supports = claims
                    .iter()
                    .filter(|s| {
                        s.claim.subject == d.selected
                            && s.claim.predicate == Predicate::Provides
                            && s.claim.value.entity() == Some(d.subject.as_str())
                            && s.claim.content_status == Status::Observed
                            && s.selection != Selection::Superseded
                            && s.applicability != Applicability::Outside
                    })
                    .collect::<Vec<_>>();
                let supported_certainly = supports.iter().any(|s| {
                    s.applicability == Applicability::Certain && s.selection == Selection::Candidate
                });
                if supports.is_empty() {
                    claims[i].applicability = Applicability::Outside;
                } else if !supported_certainly && claims[i].applicability == Applicability::Certain
                {
                    claims[i].applicability = Applicability::Uncertain;
                }
            }
        }
        mark_supersession(&mut claims, &visible_decisions);
        let mut conflicts = Vec::new();
        for c in env
            .conflicts
            .iter()
            .filter(|c| conflict_ids.contains(c.id.as_str()))
        {
            let mut lo = None;
            let mut hi = None;
            for id in &c.claim_ids {
                let claim = visible_claims
                    .iter()
                    .find(|x| &x.id == id)
                    .ok_or("conflict claim absent")?;
                lo = lo
                    .into_iter()
                    .chain(
                        claim
                            .valid_from
                            .as_deref()
                            .map(Instant::parse)
                            .transpose()?,
                    )
                    .max();
                hi = hi
                    .into_iter()
                    .chain(
                        claim
                            .valid_until
                            .as_deref()
                            .map(Instant::parse)
                            .transpose()?,
                    )
                    .min();
            }
            let outside = matches!((&lo,&hi),(Some(a),Some(b)) if a>=b)
                || lo.as_ref().is_some_and(|t| &e < t)
                || hi.as_ref().is_some_and(|t| &e >= t);
            let mut state = if outside {
                ConflictState::Outside
            } else if c.claim_ids.iter().any(|id| {
                claims
                    .iter()
                    .any(|v| &v.claim.id == id && v.applicability == Applicability::Uncertain)
            }) {
                ConflictState::Uncertain
            } else {
                ConflictState::Unresolved
            };
            let mut replacement = if state == ConflictState::Outside {
                Applicability::Outside
            } else if state == ConflictState::Uncertain {
                Applicability::Uncertain
            } else {
                Applicability::Certain
            };
            if let Some(id) = &c.resolution_decision_id {
                let d = env
                    .decisions
                    .iter()
                    .find(|d| &d.id == id && decision_visible(&d.id))
                    .ok_or("resolution absent")?;
                let resolution = applicability(&d.effective_from, &d.effective_until, &e)?;
                let canonical = claims
                    .iter()
                    .filter(|v| v.claim.decision_id.as_ref() == Some(id))
                    .map(|v| v.applicability)
                    .collect::<Vec<_>>();
                replacement =
                    if state == ConflictState::Outside || resolution == Applicability::Outside {
                        Applicability::Outside
                    } else if state == ConflictState::Unresolved
                        && resolution == Applicability::Certain
                        && canonical.contains(&Applicability::Certain)
                    {
                        Applicability::Certain
                    } else {
                        Applicability::Uncertain
                    };
                if state != ConflictState::Outside {
                    state = if replacement == Applicability::Certain {
                        ConflictState::Resolved
                    } else if replacement == Applicability::Outside {
                        state
                    } else {
                        ConflictState::Uncertain
                    };
                }
            }
            conflicts.push(ConflictView {
                conflict: c,
                state,
                selection: Selection::Candidate,
                replacement,
            });
        }
        for i in 0..conflicts.len() {
            for j in 0..conflicts.len() {
                if conflicts[j]
                    .conflict
                    .supersedes
                    .iter()
                    .any(|id| id == &conflicts[i].conflict.id)
                {
                    match conflicts[j].replacement {
                        Applicability::Certain => {
                            conflicts[i].selection = Selection::Superseded;
                            break;
                        }
                        Applicability::Uncertain => {
                            conflicts[i].selection = Selection::PossiblySuperseded
                        }
                        Applicability::Outside => {}
                    }
                }
            }
        }
        let mut entity_ids = HashSet::new();
        for c in &visible_claims {
            entity_ids.insert(c.subject.as_str());
            if let Some(id) = c.value.entity() {
                entity_ids.insert(id);
            }
        }
        // Whole-registry gaps (e.g. an incomplete sync) carry no subject. Show them only to a
        // caller who can see something, so a caller with no access still learns nothing.
        let registry_missing = match entity_ids.is_empty() {
            true => Vec::new(),
            false => env.missing.iter().filter(|m| m.subject.is_none()).collect(),
        };
        Ok(RegistryView {
            registry_id: &env.registry_id,
            entities: env
                .entities
                .iter()
                .filter(|x| entity_ids.contains(x.id.as_str()))
                .collect(),
            evidence,
            claims,
            decisions: env
                .decisions
                .iter()
                .filter(|x| decision_visible(&x.id))
                .collect(),
            conflicts,
            // Declarations have no knowledge/effective times; they are context, not historical proof.
            missing: env
                .missing
                .iter()
                .filter(|m| {
                    m.subject
                        .as_deref()
                        .is_some_and(|id| entity_ids.contains(id))
                })
                .collect(),
            registry_missing,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Candidate,
    Superseded,
    PossiblySuperseded,
}
#[derive(Debug)]
pub struct ClaimView<'a> {
    pub claim: &'a Claim,
    pub applicability: Applicability,
    pub selection: Selection,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictState {
    Outside,
    Unresolved,
    Resolved,
    Uncertain,
}
#[derive(Debug)]
pub struct ConflictView<'a> {
    pub conflict: &'a Conflict,
    pub state: ConflictState,
    pub selection: Selection,
    replacement: Applicability,
}
#[derive(Debug)]
pub struct RegistryView<'a> {
    pub registry_id: &'a str,
    pub entities: Vec<&'a Entity>,
    pub evidence: Vec<&'a Evidence>,
    pub claims: Vec<ClaimView<'a>>,
    pub decisions: Vec<&'a Decision>,
    pub conflicts: Vec<ConflictView<'a>>,
    /// Declared gaps about visible entities.
    pub missing: Vec<&'a Missing>,
    /// Subject-less (whole-registry) gaps; empty unless at least one entity is visible.
    pub registry_missing: Vec<&'a Missing>,
}

impl<'a> RegistryView<'a> {
    /// Evidence-backed alternatives only, with uncertainty retained. Never a canonical classification write.
    pub fn observed(&self) -> impl Iterator<Item = &ClaimView<'a>> {
        self.claims.iter().filter(|v| {
            v.claim.content_status == Status::Observed
                && v.applicability != Applicability::Outside
                && v.selection != Selection::Superseded
        })
    }
    pub fn plans(&self) -> impl Iterator<Item = &ClaimView<'a>> {
        self.claims.iter().filter(|v| {
            v.claim.content_status == Status::Planned && v.applicability != Applicability::Outside
        })
    }
}

fn mark_supersession(claims: &mut [ClaimView<'_>], decisions: &[&Decision]) {
    // Canonical replacement follows independently verified decision lineage, never an
    // untrusted claim edge. Other claim families retain their explicit claim lineage.
    // Plans are separate. Uncertain replacements retain both alternatives.
    for i in 0..claims.len() {
        claims[i].selection = Selection::Candidate;
        if claims[i].claim.content_status == Status::Planned
            || claims[i].applicability == Applicability::Outside
        {
            continue;
        }
        for j in 0..claims.len() {
            let replaces = if claims[i].claim.predicate == Predicate::CanonicalImplementation {
                match (&claims[i].claim.decision_id, &claims[j].claim.decision_id) {
                    (Some(previous), Some(successor)) => decisions
                        .iter()
                        .any(|d| &d.id == successor && d.supersedes.contains(previous)),
                    _ => false,
                }
            } else {
                claims[j].claim.supersedes.contains(&claims[i].claim.id)
            };
            if replaces {
                match claims[j].applicability {
                    Applicability::Certain => {
                        claims[i].selection = Selection::Superseded;
                        break;
                    }
                    Applicability::Uncertain => claims[i].selection = Selection::PossiblySuperseded,
                    Applicability::Outside => {}
                }
            }
        }
    }
}
