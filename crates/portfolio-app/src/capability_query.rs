//! Wire form of `portfolio-capability-query-v1` (D53/D54): a separate, additive local contract
//! over `capability_view`. It does not touch `portfolio-registry-query-v1`.
use crate::capability_view::{capability_view, CapabilityView, Request};
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel};
use portfolio_domain::Result;
use serde::{Deserialize, Serialize};

pub const CONTRACT: &str = "portfolio-capability-query-v1";
const MAX_LIMIT: usize = 100;
const MAX_PROVISIONS: usize = 100;

#[derive(Debug, Deserialize)]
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
    let view = capability_view(
        model,
        &Request {
            knowledge: &request.knowledge,
            effective: &request.effective,
            stale_before: &request.stale_before,
            capability: request.capability.as_deref(),
            after: request.cursor.as_deref(),
            max_capabilities: request.limit,
            max_provisions: request.max_provisions,
        },
        access,
        authority,
    )?;
    Ok(Response {
        contract: CONTRACT,
        schema_version: 1,
        partial: view.missing.iter().any(|m| m.subject.is_none()),
        view,
    })
}
