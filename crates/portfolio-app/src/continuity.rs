//! Feed resumption context from other services (#1037, M4.5). Pure and read-only.
use crate::activity_derive::{Flag as LinkFlag, LinkCandidate};
use crate::knowledge_candidates::{Candidates, KnownEntity};
use crate::publication::repository_entity_id;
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

/// A grant-visible registry relationship from the project to another entity (caller-built from a
/// `RegistryView`, so hidden entities cannot appear). `claim_id` is what a reviewer opens.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryRelation {
    pub claim_id: String,
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub object_label: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardRelation {
    DependsOn,
    Related,
    Parent,
}

impl BoardRelation {
    fn phrase(self) -> &'static str {
        match self {
            Self::DependsOn => "depends on",
            Self::Related => "related to",
            Self::Parent => "child of",
        }
    }
}

/// One Mill Board card link of the project's card, supplied by the caller and cited by locator only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoardLink {
    pub card: u64,
    pub relation: BoardRelation,
    pub other: u64,
    pub other_title: Option<String>,
}

/// Link material becomes `dependencies` observations (#1037, D94). Nothing new is matched here: derive
/// candidates stay `inferred` and `uncertain` (a name match is never verified), registry and Board
/// links are `observed`. Only the project's own links, and only between `visible` entities, are kept;
/// candidate ambiguity flags are recomputed from the visible links only (D43, as `get_activity_candidates`).
pub fn from_links(
    project_id: &str,
    visible: &[KnownEntity],
    candidates: &[LinkCandidate],
    registry: &[RegistryRelation],
    board: &[BoardLink],
) -> Vec<Observation> {
    let sees = |id: &str| visible.iter().any(|e| e.id == id);
    let mut out = Vec::new();
    if !sees(project_id) {
        return out;
    }
    let dep = |text, basis, family, locator, standing| Observation {
        field: Field::Dependencies,
        text,
        basis,
        source: Cite { family, locator },
        observed_at: None,
        standing,
    };
    for r in registry
        .iter()
        .filter(|r| r.subject == project_id && sees(&r.object))
    {
        out.push(dep(
            format!("{} {} ({})", r.predicate, r.object_label, r.object),
            Basis::Observed,
            Family::Registry,
            esc(&r.claim_id),
            Standing::Current,
        ));
    }
    // Ambiguity flags count matches across all candidates, so a hidden repository or project could
    // change them. Keep only per-repository flags and recompute the rest from authorized links.
    let authorized: Vec<&LinkCandidate> = candidates
        .iter()
        .filter(|c| sees(&repository_entity_id(c.repo_id)) && sees(&c.project_id))
        .collect();
    for c in authorized.iter().filter(|c| c.project_id == project_id) {
        let mut flags: Vec<LinkFlag> = c
            .flags
            .iter()
            .copied()
            .filter(|f| matches!(f, LinkFlag::Archived | LinkFlag::Fork))
            .collect();
        let shared = authorized.iter().filter(|o| o.repo_id == c.repo_id).count() > 1;
        let multiple = authorized
            .iter()
            .filter(|o| o.project_id == c.project_id)
            .count()
            > 1;
        flags.extend(shared.then_some(LinkFlag::SharedRepository));
        flags.extend(multiple.then_some(LinkFlag::MultipleRepositories));
        flags.sort();
        let flags: String = flags
            .iter()
            .filter_map(|f| serde_json::to_value(f).ok())
            .filter_map(|v| v.as_str().map(|s| format!("; {s}")))
            .collect();
        out.push(dep(
            format!(
                "possibly repository {} (unverified name match{flags})",
                c.repo_id
            ),
            Basis::Inferred,
            Family::Activity,
            format!("github:repository:{}", c.repo_id),
            Standing::Uncertain,
        ));
    }
    for b in board {
        let title = b
            .other_title
            .as_deref()
            .map_or(String::new(), |t| format!(": {t}"));
        out.push(dep(
            format!(
                "card #{} {} card #{}{title}",
                b.card,
                b.relation.phrase(),
                b.other
            ),
            Basis::Observed,
            Family::Board,
            format!("board:card:{}", b.card),
            Standing::Current,
        ));
    }
    out
}
