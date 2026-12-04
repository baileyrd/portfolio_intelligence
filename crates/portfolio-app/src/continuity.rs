//! Feed resumption context from other services (#1037, M4.5). Pure and read-only.
use crate::knowledge_candidates::Candidates;
use portfolio_domain::continuity::{Basis, Cite, Family, Field, Observation, Standing};
use portfolio_domain::initiative::{Flag, Kind, Origin, Stance};

/// Percent-escape the characters that structure a citation, so opaque scope, source and memory ids
/// (which may contain `/`, `:` or `@`) can never make two different sources share one locator.
fn esc(part: &str) -> String {
    part.replace('%', "%25")
        .replace('/', "%2F")
        .replace(':', "%3A")
        .replace('@', "%40")
}

/// Expired, superseded and dormant memories are history; conflicting and unknown ones are uncertain.
/// Historical outranks uncertain when both apply.
fn standing(flags: &[Flag]) -> Standing {
    let has = |f| flags.contains(&f);
    if has(Flag::Expired) || has(Flag::Superseded) || has(Flag::Dormant) {
        Standing::Historical
    } else if has(Flag::Conflicting) || has(Flag::UnknownStatus) {
        Standing::Uncertain
    } else {
        Standing::Current
    }
}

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
                    scope_id,
                    source_id,
                    sha256,
                    locator,
                } => (
                    Family::Knowledge,
                    format!(
                        "{}/{}:{}@{sha256}",
                        esc(scope_id),
                        esc(source_id),
                        esc(locator)
                    ),
                ),
                Origin::Memory {
                    scope_id,
                    memory_id,
                    revision,
                } => (
                    Family::Memory,
                    match revision {
                        Some(r) => format!("{}/{}@{}", esc(scope_id), esc(memory_id), esc(r)),
                        None => format!("{}/{}", esc(scope_id), esc(memory_id)),
                    },
                ),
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
                // A memory revision is the service's `updated_at`; knowledge imports carry no time here.
                observed_at: match &i.origin {
                    Origin::Memory { revision, .. } => revision.clone(),
                    Origin::Knowledge { .. } => None,
                },
                standing: standing(&i.flags),
            })
        })
        .collect()
}
