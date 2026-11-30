//! Evidence-backed project resumption context (#1037, M4.5).
//!
//! Every asserted fact carries its sources; what no source establishes is `unknown`, never filled
//! in. Dormancy is an advisory hint, not a classification (D1, D9). Observed, inferred, planned and
//! owner-stated stay distinct (D10).
use crate::initiative::normalize;
use crate::memory::epoch_seconds;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ANALYZER: &str = "resumption-context/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Purpose,
    Goals,
    ImplementationStatus,
    LastMeaningfulActivity,
    Completed,
    Unfinished,
    Blockers,
    Dependencies,
    Decisions,
    NextAction,
}

impl Field {
    /// One true value at a time: differing evidence is a conflict, not a list.
    fn single_valued(self) -> bool {
        matches!(
            self,
            Self::Purpose | Self::ImplementationStatus | Self::NextAction
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Registry,
    Activity,
    Knowledge,
    Memory,
    Board,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Observed,
    Inferred,
    Planned,
    OwnerStated,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Available,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Cite {
    pub family: Family,
    /// Where to find it: card number, memory id, document locator, evidence id.
    pub locator: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub field: Field,
    pub text: String,
    pub basis: Basis,
    pub source: Cite,
    /// RFC 3339 time of the evidence; unknown is `None`.
    pub observed_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeInput {
    pub project_id: String,
    pub name: String,
    pub as_of: String,
    pub stale_after_days: u32,
    pub dormant_after_days: u32,
    pub sources: BTreeMap<Family, SourceStatus>,
    /// Repository metadata only (`pushed_at`); never counted as meaningful activity.
    pub last_push: Option<String>,
    pub observations: Vec<Observation>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Item {
    pub text: String,
    pub basis: Basis,
    pub sources: Vec<Cite>,
    pub stale: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FieldState {
    Known {
        items: Vec<Item>,
    },
    /// Single-valued field with differing evidence; all candidates shown, none chosen.
    Conflicting {
        items: Vec<Item>,
    },
    NoEvidence,
    /// Nothing known and these sources could not be read, so absence proves nothing.
    SourceUnavailable {
        sources: Vec<Family>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dormancy {
    Recent,
    /// Old activity and no open intent recorded.
    Dormant,
    /// Old activity but a blocker, unfinished work or next action is still on record: not abandoned.
    DormantWithOpenIntent,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Resumption {
    pub analyzer: String,
    pub project_id: String,
    pub name: String,
    pub as_of: String,
    pub dormancy: Dormancy,
    pub last_push: Option<String>,
    pub sources: BTreeMap<Family, SourceStatus>,
    pub fields: BTreeMap<Field, FieldState>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResumeError {
    BadTimestamp,
}

const DAY: i64 = 86_400;

pub fn resume(input: &ResumeInput) -> Result<Resumption, ResumeError> {
    let now = epoch_seconds(&input.as_of).ok_or(ResumeError::BadTimestamp)?;
    let age_days = |ts: &Option<String>| -> Option<i64> {
        ts.as_deref()
            .and_then(epoch_seconds)
            .map(|t| (now - t) / DAY)
    };
    let down: Vec<Family> = input
        .sources
        .iter()
        .filter(|(_, s)| **s == SourceStatus::Unavailable)
        .map(|(f, _)| *f)
        .collect();
    let all = [
        Field::Purpose,
        Field::Goals,
        Field::ImplementationStatus,
        Field::LastMeaningfulActivity,
        Field::Completed,
        Field::Unfinished,
        Field::Blockers,
        Field::Dependencies,
        Field::Decisions,
        Field::NextAction,
    ];
    let mut fields = BTreeMap::new();
    for field in all {
        let mut merged: BTreeMap<String, Item> = BTreeMap::new();
        for o in input
            .observations
            .iter()
            .filter(|o| o.field == field && !o.text.trim().is_empty())
        {
            let stale =
                age_days(&o.observed_at).is_some_and(|d| d > i64::from(input.stale_after_days));
            let item = merged.entry(normalize(&o.text)).or_insert_with(|| Item {
                text: o.text.trim().to_string(),
                basis: o.basis,
                sources: Vec::new(),
                stale,
            });
            item.basis = item.basis.min(o.basis);
            item.stale &= stale;
            if !item.sources.contains(&o.source) {
                item.sources.push(o.source.clone());
            }
        }
        let items: Vec<Item> = merged
            .into_values()
            .map(|mut i| {
                i.sources.sort();
                i
            })
            .collect();
        let state = match items.len() {
            0 if down.is_empty() => FieldState::NoEvidence,
            0 => FieldState::SourceUnavailable {
                sources: down.clone(),
            },
            n if n > 1 && field.single_valued() => FieldState::Conflicting { items },
            _ => FieldState::Known { items },
        };
        fields.insert(field, state);
    }
    let latest = input
        .observations
        .iter()
        .filter(|o| o.field == Field::LastMeaningfulActivity)
        .filter_map(|o| o.observed_at.as_deref().and_then(epoch_seconds))
        .max();
    let open = [Field::Unfinished, Field::Blockers, Field::NextAction]
        .iter()
        .any(|f| {
            matches!(
                fields.get(f),
                Some(FieldState::Known { .. } | FieldState::Conflicting { .. })
            )
        });
    let dormancy = match latest {
        None => Dormancy::Unknown,
        Some(t) if (now - t) / DAY <= i64::from(input.dormant_after_days) => Dormancy::Recent,
        Some(_) if open => Dormancy::DormantWithOpenIntent,
        Some(_) => Dormancy::Dormant,
    };
    Ok(Resumption {
        analyzer: ANALYZER.into(),
        project_id: input.project_id.clone(),
        name: input.name.clone(),
        as_of: input.as_of.clone(),
        dormancy,
        last_push: input.last_push.clone(),
        sources: input.sources.clone(),
        fields,
    })
}
