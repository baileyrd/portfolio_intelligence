//! Read-only priority report and what-if comparisons over one operator-supplied input file (U7, D126).
//!
//! Advisory and offline: it ranks nothing in Mill Board and changes nothing (D1, D9). When a visible
//! set is given (the workbench passes the registry grant's entities, D123), every assessment,
//! prerequisite, scenario and stale mark that touches another subject is dropped *before* ranking, so
//! a hidden subject can change neither a position nor a count and leaves no trace (D43).
use crate::priority_report::{evidence, report};
use crate::whatif::{compare, Action, Graph, Scenario};
use portfolio_domain::prioritization::{Assessment, PriorityConfig};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const INPUT_CONTRACT: &str = "portfolio-priorities-input-v1";
pub const REPORT_CONTRACT: &str = "portfolio-priorities-report-v1";
pub const MAX_ASSESSMENTS: usize = 500;
pub const MAX_SCENARIOS: usize = 50;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub contract: String,
    pub assessments: Vec<Assessment>,
    pub config: PriorityConfig,
    #[serde(default)]
    pub graph: Graph,
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
    /// Subjects whose evidence is stale; the caller's policy, stated here, never guessed. Every evidence
    /// id the subject's assessment cites counts as stale, and so does that id in any other assessment.
    #[serde(default)]
    pub stale_subjects: BTreeSet<String>,
}

impl Input {
    /// Parse and check the contract and size bounds.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let i: Input = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if i.contract != INPUT_CONTRACT {
            return Err(format!(
                "priorities input must declare contract {INPUT_CONTRACT}"
            ));
        }
        let mut subjects = BTreeSet::new();
        if let Some(a) = i.assessments.iter().find(|a| !subjects.insert(a.subject())) {
            return Err(format!(
                "priorities input holds more than one assessment of {:?}",
                a.subject()
            ));
        }
        if i.assessments.len() > MAX_ASSESSMENTS || i.scenarios.len() > MAX_SCENARIOS {
            return Err(format!(
                "priorities input holds more than {MAX_ASSESSMENTS} assessments or {MAX_SCENARIOS} scenarios"
            ));
        }
        Ok(i)
    }
}

fn scenario_subjects(s: &Scenario) -> Vec<&str> {
    let mut ids = vec![s.subject.as_str()];
    if let Action::Consolidate { into } = &s.action {
        ids.push(into);
    }
    ids.extend(s.overrides.iter().map(|(id, _, _)| id.as_str()));
    ids
}

/// The report and one comparison (or an error entry) per scenario, cut to `visible` when given.
pub fn build(input: &Input, visible: Option<&BTreeSet<String>>) -> Value {
    let sees = |id: &str| visible.is_none_or(|v| v.contains(id));
    let assessments: Vec<Assessment> = input
        .assessments
        .iter()
        .filter(|a| sees(a.subject()))
        .cloned()
        .collect();
    let graph = Graph {
        // Every edge that touches a hidden subject is dropped. A visible subject whose only declared
        // prerequisites were hidden also loses its entry: the graph treats "has an entry" as "known",
        // so keeping an empty entry would make a visible subject look like a declared leaf (no known
        // blocker) exactly when a hidden prerequisite exists, and unknown when it does not. An entry
        // that was empty to begin with is the operator's own statement and stays.
        prerequisites: input
            .graph
            .prerequisites
            .iter()
            .filter(|(k, _)| sees(k))
            .filter_map(|(k, v)| {
                let seen: BTreeSet<String> = v.iter().filter(|n| sees(n)).cloned().collect();
                (!seen.is_empty() || v.is_empty()).then(|| (k.clone(), seen))
            })
            .collect::<BTreeMap<_, _>>(),
        resolved: input
            .graph
            .resolved
            .iter()
            .filter(|n| sees(n))
            .cloned()
            .collect(),
    };
    // Scoring asks about the evidence a contribution cites, so a stale subject marks every evidence id
    // its own assessment cites (an owner estimate cites none and has nothing to go stale).
    let stale: BTreeSet<String> = assessments
        .iter()
        .filter(|a| input.stale_subjects.contains(a.subject()))
        .flat_map(evidence)
        .collect();
    let is_stale = |id: &str| stale.contains(id);
    let comparisons: Vec<Value> = input
        .scenarios
        .iter()
        .filter(|s| scenario_subjects(s).into_iter().all(sees))
        .map(
            |s| match compare(&assessments, &input.config, &graph, s, &is_stale) {
                Ok(c) => json!({"scenario": s.id, "comparison": c}),
                Err(e) => json!({"scenario": s.id, "error": e}),
            },
        )
        .collect();
    json!({
        "contract": REPORT_CONTRACT,
        "schema_version": 1,
        "report": report(&assessments, &input.config, &graph, &is_stale),
        "comparisons": comparisons,
    })
}
