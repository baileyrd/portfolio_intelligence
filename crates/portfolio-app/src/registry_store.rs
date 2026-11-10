//! Narrow persistence seam for the independent registry model and filtered local queries.
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel};
use portfolio_domain::Result;

/// Snapshots retain exact input bytes. Implementations must validate immutable successors
/// and recheck current grants/authority on writes and every restored model.
/// A restored/cached model must also receive current trust ports for `view`.
pub trait RegistryStore {
    fn publish(
        &mut self,
        raw_snapshot: &[u8],
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool>;
    fn restore(
        &self,
        registry_id: &str,
        digest: Option<&str>,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<RegistryModel>;
    /// Read-only query snapshot. Validate integrity/lineage; raw records stay private
    /// inside the model. Query/view access and authority are checked on every read.
    fn query_snapshot(&self, registry_id: &str) -> Result<RegistryModel>;
    fn rebuild(
        &mut self,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<()>;
}
