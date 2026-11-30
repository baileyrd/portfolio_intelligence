//! Feed resumption context from other services (#1037, M4.5). Pure and read-only.
use crate::knowledge_candidates::Candidates;
use portfolio_domain::continuity::{Basis, Cite, Family, Field, Observation};
use portfolio_domain::initiative::{Kind, Origin, Stance};

/// Candidates become cited observations. Only decisions and requirements map to a field; ideas,
/// research and project mentions are not facts about status, so they are left out rather than guessed.
pub fn from_candidates(c: &Candidates) -> Vec<Observation> {
    c.items
        .iter()
        .filter_map(|i| {
            let field = match i.kind {
                Kind::Decision => Field::Decisions,
                Kind::Requirement => Field::Goals,
                _ => return None,
            };
            let (family, locator) = match &i.origin {
                Origin::Knowledge {
                    source_id, locator, ..
                } => (Family::Knowledge, format!("{source_id}:{locator}")),
                Origin::Memory { memory_id, .. } => (Family::Memory, memory_id.clone()),
            };
            let basis = if i.stance == Stance::OwnerStated {
                Basis::OwnerStated
            } else {
                Basis::Inferred
            };
            Some(Observation {
                field,
                text: i.name.clone(),
                basis,
                source: Cite { family, locator },
                observed_at: None,
            })
        })
        .collect()
}
