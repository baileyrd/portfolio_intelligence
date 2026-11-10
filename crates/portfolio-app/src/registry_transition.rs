//! Pure v1 transition preparation. No destination publication, storage migration or ID guessing.
use portfolio_domain::{registry::EntityKind, Portfolio, Result};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityMapping {
    pub snapshot_sha256: String,
    pub kind: EntityKind,
    pub old_id: String,
    pub new_id: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct V1Transition {
    raw_snapshot: Vec<u8>,
    digest: String,
    registry_id: String,
    mappings: Vec<IdentityMapping>,
}
impl V1Transition {
    /// Caller supplies explicit identities. This does not assert continuity with another snapshot.
    /// Artifact verification remains the existing fixture adapter's responsibility.
    pub fn prepare(
        raw_snapshot: &[u8],
        registry_id: &str,
        mut mappings: Vec<IdentityMapping>,
    ) -> Result<Self> {
        if registry_id.trim().is_empty() {
            return Err("missing destination registry identity".into());
        }
        let old: Portfolio = serde_json::from_slice(raw_snapshot)?;
        old.validate()?;
        let digest = format!("{:x}", Sha256::digest(raw_snapshot));
        let mut expected = old
            .projects
            .iter()
            .map(|p| ("project", p.id.as_str()))
            .chain(
                old.repositories
                    .iter()
                    .map(|r| ("repository", r.id.as_str())),
            )
            .collect::<HashSet<_>>();
        let mut targets = HashSet::new();
        for m in &mappings {
            let kind = match m.kind {
                EntityKind::Project => "project",
                EntityKind::Repository => "repository",
                _ => return Err("unreviewed v1 identity mapping kind".into()),
            };
            if m.snapshot_sha256 != digest
                || m.new_id.trim().is_empty()
                || !expected.remove(&(kind, m.old_id.as_str()))
                || !targets.insert(m.new_id.as_str())
            {
                return Err("invalid/colliding digest-scoped identity mapping".into());
            }
        }
        if !expected.is_empty() {
            return Err("incomplete v1 identity crosswalk".into());
        }
        mappings.sort_by(|a, b| {
            (&a.old_id, format!("{:?}", a.kind)).cmp(&(&b.old_id, format!("{:?}", b.kind)))
        });
        Ok(Self {
            raw_snapshot: raw_snapshot.to_vec(),
            digest,
            registry_id: registry_id.into(),
            mappings,
        })
    }
    pub fn original_bytes(&self) -> &[u8] {
        &self.raw_snapshot
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn registry_id(&self) -> &str {
        &self.registry_id
    }
    pub fn mappings(&self) -> &[IdentityMapping] {
        &self.mappings
    }
}
