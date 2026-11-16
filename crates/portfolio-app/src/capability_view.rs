//! Current-grant-filtered capability/implementation view (#1046 increment, D52, Q2/C4).
//!
//! Built on `RegistryModel::view` and `taxonomy::index`: the grant is rechecked on every call,
//! so a cached model never widens access. Output is bounded, sorted and serializable. Observed,
//! inferred and planned stay separate; nothing here infers equivalence, a canonical choice or an
//! approval. A denied capability and a nonexistent one give the same empty answer.
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel, Selection};
use crate::registry_query::hash;
use portfolio_domain::registry::{Applicability, Basis, Instant, Missing};
use portfolio_domain::taxonomy::index;
use portfolio_domain::{Result, Status};
use serde::Serialize;
use std::collections::HashMap;

const MAX_BOUND: usize = 1000;
/// The one diagnostic for any unusable cursor: unknown, hidden, forged or stale alike.
pub const INVALID_CURSOR: &str = "invalid or changed cursor";

pub struct Request<'a> {
    pub knowledge: &'a str,
    pub effective: &'a str,
    /// Evidence retrieved before this instant is labelled stale.
    pub stale_before: &'a str,
    /// One capability by ID, or all visible ones.
    pub capability: Option<&'a str>,
    /// Resume after this visible capability ID. A hidden or unknown ID is one [`INVALID_CURSOR`] error.
    pub after: Option<&'a str>,
    pub max_capabilities: usize,
    pub max_provisions: usize,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct CapabilityView {
    /// SHA-256 of the complete visible answer for this request's filters, times and cutoff,
    /// independent of paging. Hidden-only changes leave it unchanged.
    pub snapshot: String,
    pub capabilities: Vec<CapabilityOut>,
    /// More visible capabilities exist than `max_capabilities`. Never a completeness claim.
    pub truncated: bool,
    /// Pass as `after` for the next page. Present exactly when `truncated`.
    pub next: Option<String>,
    /// Declared gaps about visible entities, plus whole-registry gaps (no subject, e.g. an
    /// incomplete sync) when the caller can see at least one entity. No access shows none.
    pub missing: Vec<Missing>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct CapabilityOut {
    pub id: String,
    pub label: String,
    pub provisions: Vec<ProvisionOut>,
    pub provisions_truncated: bool,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct ProvisionOut {
    pub implementation_id: String,
    pub implementation_label: String,
    pub repositories: Vec<String>,
    pub status: Status,
    pub basis: Basis,
    pub applicability: &'static str,
    pub selection: &'static str,
    pub claim_id: String,
    pub evidence_ids: Vec<String>,
    /// Any cited evidence is older than `stale_before` (or its time is unreadable).
    pub stale: bool,
}

pub fn capability_view(
    model: &RegistryModel,
    request: &Request,
    access: &impl RegistryAccess,
    authority: &impl DecisionAuthority,
) -> Result<CapabilityView> {
    let bounds = 1..=MAX_BOUND;
    if !bounds.contains(&request.max_capabilities) || !bounds.contains(&request.max_provisions) {
        return Err("bounds must be 1..=1000".into());
    }
    let stale_before = Instant::parse(request.stale_before)?;
    let view = model.view(request.knowledge, request.effective, access, authority)?;
    let labels: HashMap<_, _> = view
        .claims
        .iter()
        .map(|v| (v.claim.id.as_str(), (v.applicability, v.selection)))
        .collect();
    let old: HashMap<_, _> = view
        .evidence
        .iter()
        .map(|e| {
            let stale = Instant::parse(&e.retrieved_at).map_or(true, |t| t < stale_before);
            (e.id.as_str(), stale)
        })
        .collect();
    let claims = view
        .claims
        .iter()
        .filter(|v| v.applicability != Applicability::Outside)
        .map(|v| v.claim);
    // Map the complete visible answer first: the snapshot covers every page, never hidden data.
    let mut capabilities: Vec<CapabilityOut> = index(view.entities.iter().copied(), claims)
        .into_iter()
        .filter(|e| request.capability.is_none_or(|id| e.capability.id == id))
        .map(|e| CapabilityOut {
            id: e.capability.id.clone(),
            label: e.capability.label.clone(),
            provisions_truncated: false,
            provisions: e
                .provisions
                .iter()
                .map(|p| {
                    let (applicability, selection) = labels[p.claim_id];
                    ProvisionOut {
                        implementation_id: p.implementation.id.clone(),
                        implementation_label: p.implementation.label.clone(),
                        repositories: p.repositories.iter().map(|r| r.to_string()).collect(),
                        status: p.status,
                        basis: p.basis,
                        applicability: applicability_name(applicability),
                        selection: selection_name(selection),
                        claim_id: p.claim_id.into(),
                        evidence_ids: p.evidence_ids.to_vec(),
                        stale: p
                            .evidence_ids
                            .iter()
                            .any(|id| old.get(id.as_str()).copied().unwrap_or(true)),
                    }
                })
                .collect(),
        })
        .collect();
    let mut missing: Vec<Missing> = view
        .missing
        .iter()
        .chain(&view.registry_missing)
        .map(|m| (*m).clone())
        .collect();
    missing.sort_by(|a, b| (&a.subject, &a.dimension).cmp(&(&b.subject, &b.dimension)));
    let snapshot = hash(&(&capabilities, &missing))?;
    if let Some(after) = request.after {
        let at = capabilities
            .iter()
            .position(|c| c.id == after)
            .ok_or(INVALID_CURSOR)?;
        capabilities.drain(..=at);
    }
    let truncated = capabilities.len() > request.max_capabilities;
    capabilities.truncate(request.max_capabilities);
    for c in &mut capabilities {
        c.provisions_truncated = c.provisions.len() > request.max_provisions;
        c.provisions.truncate(request.max_provisions);
    }
    let next = truncated
        .then(|| capabilities.last().map(|c| c.id.clone()))
        .flatten();
    Ok(CapabilityView {
        snapshot,
        capabilities,
        truncated,
        next,
        missing,
    })
}

fn applicability_name(a: Applicability) -> &'static str {
    match a {
        Applicability::Certain => "certain",
        Applicability::Uncertain => "uncertain",
        Applicability::Outside => "outside",
    }
}
fn selection_name(s: Selection) -> &'static str {
    match s {
        Selection::Candidate => "candidate",
        Selection::Superseded => "superseded",
        Selection::PossiblySuperseded => "possibly_superseded",
    }
}
