//! Wire form of `portfolio-capability-query-v1` (D53/D54): a separate, additive local contract
//! over `capability_view`. It does not touch `portfolio-registry-query-v1`.
use crate::capability_view::{capability_view, CapabilityView, Request, INVALID_CURSOR};
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel};
use crate::registry_query::hash;
use portfolio_domain::Result;
use serde::{Deserialize, Serialize};

pub const CONTRACT: &str = "portfolio-capability-query-v1";
const MAX_LIMIT: usize = 100;
const MAX_PROVISIONS: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireRequest {
    pub contract: String,
    pub knowledge: String,
    pub effective: String,
    pub stale_before: String,
    /// Capabilities per page, 1..=100.
    pub limit: usize,
    /// Provisions per capability, 1..=100.
    pub max_provisions: usize,
    pub capability: Option<String>,
    /// The previous response's `next`, copied unchanged. Opaque.
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub contract: &'static str,
    pub schema_version: u32,
    /// The registry has a whole-registry gap (for example an incomplete sync): the answer is
    /// valid but partial and must not be read as complete or current.
    pub partial: bool,
    #[serde(flatten)]
    pub view: CapabilityView,
}

/// Unknown contract, bad bounds or a bad cursor are errors; empty and denied are valid answers.
pub fn query(
    model: &RegistryModel,
    request: &WireRequest,
    access: &impl RegistryAccess,
    authority: &impl DecisionAuthority,
) -> Result<Response> {
    if request.contract != CONTRACT {
        return Err("unsupported capability query contract".into());
    }
    if !(1..=MAX_LIMIT).contains(&request.limit)
        || !(1..=MAX_PROVISIONS).contains(&request.max_provisions)
    {
        return Err("limit and max_provisions must be 1..=100".into());
    }
    // A cursor is `{binding}:{after}`; the binding covers the whole request (bar the cursor)
    // and the complete visible answer, so any change between pages rejects it.
    let (token, after) = match request.cursor.as_deref() {
        None => (None, None),
        Some(c) => {
            let (t, id) = c.split_once(':').ok_or(INVALID_CURSOR)?;
            (Some(t), Some(id))
        }
    };
    let mut view = capability_view(
        model,
        &Request {
            knowledge: &request.knowledge,
            effective: &request.effective,
            stale_before: &request.stale_before,
            capability: request.capability.as_deref(),
            after,
            max_capabilities: request.limit,
            max_provisions: request.max_provisions,
        },
        access,
        authority,
    )?;
    let unbound = WireRequest {
        cursor: None,
        ..request.clone()
    };
    let binding = hash(&(view.snapshot.as_str(), &unbound))?;
    if token.is_some_and(|t| t != binding) {
        return Err(INVALID_CURSOR.into());
    }
    view.next = view.next.map(|id| format!("{binding}:{id}"));
    Ok(Response {
        contract: CONTRACT,
        schema_version: 1,
        partial: view.missing.iter().any(|m| m.subject.is_none()),
        view,
    })
}
