//! Read-only what-if comparison of owner scenarios (#1044 / M6.3).
//!
//! A scenario is an owner-supplied hypothesis (resume, consolidate or archive a subject, plus
//! optional estimate overrides). It is compared against the baseline ranking and reported; nothing is
//! applied, scheduled or written to Mill Board (D1, D9). Feasibility is never optimistic: a cycle,
//! an unresolved prerequisite, an unknown node or an unknown effort is reported as such.
use crate::scoring::{rank, Ranked};
use portfolio_domain::prioritization::{Assessment, Estimate, Factor, PriorityConfig};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Prerequisite edges between subjects (`a` needs `b`) and which subjects are already resolved.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub prerequisites: BTreeMap<String, BTreeSet<String>>,
    pub resolved: BTreeSet<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Resume,
    Consolidate { into: String },
    Archive,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub subject: String,
    pub action: Action,
    /// Owner estimate overrides applied to the scenario ranking only.
    pub overrides: Vec<(String, Factor, Estimate)>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Feasibility {
    /// Nothing known blocks it. Still an assumption, not a plan.
    NoKnownBlocker,
    Blocked {
        unresolved: Vec<String>,
    },
    Cyclic {
        cycle: Vec<String>,
    },
    Unknown {
        reasons: Vec<String>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    LosesPrerequisite,
    GainsProgress,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Downstream {
    pub subject: String,
    pub effect: Effect,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RankChange {
    pub subject: String,
    pub before: usize,
    pub after: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Comparison {
    pub scenario: String,
    pub baseline: Vec<Ranked>,
    pub projected: Vec<Ranked>,
    pub rank_changes: Vec<RankChange>,
    pub feasibility: Feasibility,
    /// Transitive dependents. Their score impact is unknown unless the scenario overrides it.
    pub downstream: Vec<Downstream>,
    pub assumptions: Vec<String>,
}

/// First cycle reachable from `start` along prerequisite edges, rotated to its smallest member.
fn find_cycle(g: &Graph, start: &str) -> Option<Vec<String>> {
    fn visit<'a>(
        g: &'a Graph,
        n: &'a str,
        path: &mut Vec<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Option<Vec<String>> {
        if let Some(i) = path.iter().position(|p| *p == n) {
            let mut c: Vec<String> = path[i..].iter().map(|s| s.to_string()).collect();
            let min = (0..c.len()).min_by_key(|&k| &c[k]).unwrap_or(0);
            c.rotate_left(min);
            return Some(c);
        }
        if !done.insert(n) {
            return None;
        }
        path.push(n);
        for next in g.prerequisites.get(n).into_iter().flatten() {
            if let Some(c) = visit(g, next, path, done) {
                return Some(c);
            }
        }
        path.pop();
        None
    }
    visit(g, start, &mut Vec::new(), &mut BTreeSet::new())
}

/// Everything that transitively needs `subject`, in subject order. Cycle-safe.
fn dependents(g: &Graph, subject: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut frontier = vec![subject.to_owned()];
    while let Some(n) = frontier.pop() {
        for (dep, needs) in &g.prerequisites {
            if needs.contains(&n) && dep != subject && found.insert(dep.clone()) {
                frontier.push(dep.clone());
            }
        }
    }
    found
}

fn known(g: &Graph, n: &str) -> bool {
    g.prerequisites.contains_key(n)
        || g.resolved.contains(n)
        || g.prerequisites.values().any(|v| v.contains(n))
}

/// Feasibility of `s` over `g`. `subject` is the scenario subject's assessment, if any.
pub fn feasibility(g: &Graph, s: &Scenario, subject: Option<&Assessment>) -> Feasibility {
    let mut reasons = Vec::new();
    if !known(g, &s.subject) {
        reasons.push(format!(
            "subject {} is not in the dependency graph",
            s.subject
        ));
    }
    if let Action::Consolidate { into } = &s.action {
        if !known(g, into) {
            reasons.push(format!(
                "consolidation target {into} is not in the dependency graph"
            ));
        }
    }
    if let Some(cycle) = find_cycle(g, &s.subject) {
        return Feasibility::Cyclic { cycle };
    }
    if s.action == Action::Resume {
        let unresolved: Vec<String> = g
            .prerequisites
            .get(&s.subject)
            .into_iter()
            .flatten()
            .filter(|p| !g.resolved.contains(*p))
            .cloned()
            .collect();
        if !unresolved.is_empty() {
            return Feasibility::Blocked { unresolved };
        }
        let effort = subject.map(|a| a.estimate(Factor::RemainingEffort));
        if !matches!(effort, Some(Estimate::Known { .. })) {
            reasons.push("remaining effort is unknown or the subject has no assessment".into());
        }
    }
    if reasons.is_empty() {
        Feasibility::NoKnownBlocker
    } else {
        Feasibility::Unknown { reasons }
    }
}

fn project(assessments: &[Assessment], s: &Scenario) -> Result<Vec<Assessment>, String> {
    let mut out = Vec::with_capacity(assessments.len());
    for a in assessments {
        let estimates = Factor::ALL.map(|f| {
            let over = s
                .overrides
                .iter()
                .find(|(id, of, _)| id == a.subject() && *of == f);
            (
                f,
                over.map_or_else(|| a.estimate(f).clone(), |(_, _, e)| e.clone()),
            )
        });
        out.push(Assessment::new(a.subject(), estimates).map_err(|e| e.to_string())?);
    }
    if let Some((id, f, _)) = s
        .overrides
        .iter()
        .find(|(id, _, _)| !assessments.iter().any(|a| a.subject() == id))
    {
        return Err(format!("override for unknown subject {id} ({f:?})"));
    }
    Ok(out)
}

/// Compare `scenario` with the baseline. `Err` means the scenario itself is invalid (a bad override).
pub fn compare(
    assessments: &[Assessment],
    config: &PriorityConfig,
    graph: &Graph,
    scenario: &Scenario,
    is_stale: &dyn Fn(&str) -> bool,
) -> Result<Comparison, String> {
    let baseline = rank(assessments, config, is_stale);
    let projected = rank(&project(assessments, scenario)?, config, is_stale);
    let position =
        |r: &[Ranked], id: &str| r.iter().find(|x| x.score.subject == id).map(|x| x.position);
    let rank_changes = baseline
        .iter()
        .filter_map(|b| {
            let after = position(&projected, &b.score.subject)?;
            (after != b.position).then(|| RankChange {
                subject: b.score.subject.clone(),
                before: b.position,
                after,
            })
        })
        .collect();
    let effect = match scenario.action {
        Action::Resume => Effect::GainsProgress,
        _ => Effect::LosesPrerequisite,
    };
    let subject = assessments.iter().find(|a| a.subject() == scenario.subject);
    let mut assumptions = vec![
        "Scenario is hypothetical; nothing is applied, scheduled or written to Mill Board."
            .to_owned(),
        "Downstream score impact is unknown unless an override states it.".to_owned(),
    ];
    if let Action::Consolidate { into } = &scenario.action {
        assumptions.push(format!(
            "Dependents would need re-pointing to {into}; functionality loss is unverified."
        ));
    }
    Ok(Comparison {
        scenario: scenario.id.clone(),
        baseline,
        projected,
        rank_changes,
        feasibility: feasibility(graph, scenario, subject),
        downstream: dependents(graph, &scenario.subject)
            .into_iter()
            .map(|subject| Downstream { subject, effect })
            .collect(),
        assumptions,
    })
}
