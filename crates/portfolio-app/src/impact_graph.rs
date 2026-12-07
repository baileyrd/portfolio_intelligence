//! Persisted, commit-stamped Layer 1 impact graph (#1719 slice 1, D138, D141, D142).
//!
//! Rebuilds the #1030 [`depgraph`] from an operator-supplied manifest bundle, stores it as one
//! versioned document, and answers read-only dependents/dependencies queries. Every answer names the
//! commit each repository was built from and is compared with the caller's current commits: a
//! mismatch is `stale`, no comparison is `unchecked`, and neither is ever served as current (D10).
//! Nothing is fetched or executed here; the query path needs no token (D93).
use crate::cargo::{inventory_repository, Inventory, Limits};
use crate::content::{ContentRead, ContentReadPort};
use crate::depgraph::{Edge, Graph, NodeId, Reached, UnknownPackage};
use portfolio_domain::content::{ContentFile, ContentOutcome};
use portfolio_domain::source::{SourceKind, SourceReadError, SourceScope};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const GRAPH_CONTRACT: &str = "portfolio-impact-graph-v1";
pub const BUNDLE_CONTRACT: &str = "portfolio-cargo-bundle-v1";
const ANALYZER: &str = "impact-graph/1";
const LIMITS: Limits = Limits {
    max_manifests: 200,
    max_bytes_per_file: 65_536,
};

/// Operator-supplied input: per repository, one exact commit, its full file listing, and the text of
/// each `Cargo.toml` at that commit. The file is the contract; nothing is fetched (D99 pattern).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub contract: String,
    pub repositories: Vec<BundleRepo>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BundleRepo {
    pub repository_id: String,
    pub commit: String,
    pub paths: Vec<String>,
    pub manifests: Vec<BundleFile>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BundleFile {
    pub path: String,
    pub blob_id: String,
    pub text: String,
}

impl ContentReadPort for BundleRepo {
    fn read(&self, r: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
        let found = self
            .manifests
            .iter()
            .find(|f| r.commit == self.commit && f.path == r.path);
        Ok(
            found.map_or(ContentOutcome::Missing, |f| ContentOutcome::Found {
                file: ContentFile {
                    repository_id: self.repository_id.clone(),
                    path: f.path.clone(),
                    commit: self.commit.clone(),
                    blob_id: f.blob_id.clone(),
                    text: f.text.clone(),
                },
            }),
        )
    }
}

/// What one repository was built from. `complete` is false when its inventory has gaps, a duplicate
/// package name or an unresolved dependency, or when it holds no manifest at all.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stamp {
    pub repository_id: String,
    pub commit: String,
    pub complete: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NodeRec {
    pub repository_id: String,
    pub package: String,
    pub path: String,
}

/// The persisted graph. `digest` covers `repositories`, `nodes` and `edges` only, so a rebuild from
/// the same bundle is byte-identical apart from `built_at`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GraphDoc {
    pub contract: String,
    pub analyzer: String,
    pub built_at: String,
    pub digest: String,
    pub repositories: Vec<Stamp>,
    pub nodes: Vec<NodeRec>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum LoadError {
    Contract(String),
    Digest,
    Duplicate(String),
    /// Two manifest records for one path of one repository: which one is true is not decidable.
    DuplicateManifest(String, String),
    /// Two records for one source file path in a source bundle.
    DuplicateFile(String),
    /// A source path that is absolute, empty or leaves the repository.
    UnsafePath(String),
    /// More source files than the bound allows.
    TooManyFiles(usize),
    /// A stored graph whose indexes point outside its own tables.
    Corrupt,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Contract(c) => write!(f, "unsupported contract {c:?}; rebuild with impact-build"),
            Self::Digest => f.write_str("graph digest mismatch; the file was edited or corrupt"),
            Self::Duplicate(r) => write!(f, "repository {r:?} appears twice"),
            Self::DuplicateFile(p) => write!(f, "source file {p:?} appears twice"),
            Self::UnsafePath(p) => write!(f, "unsafe source path {p:?}"),
            Self::TooManyFiles(n) => write!(f, "{n} source files exceeds the bound"),
            Self::Corrupt => f.write_str("graph file is inconsistent; rebuild it"),
            Self::DuplicateManifest(r, p) => {
                write!(f, "repository {r:?} has two manifest records for {p:?}")
            }
        }
    }
}
impl std::error::Error for LoadError {}

fn digest(repositories: &[Stamp], nodes: &[NodeRec], edges: &[Edge]) -> String {
    let bytes = serde_json::to_vec(&(repositories, nodes, edges)).unwrap_or_default();
    format!("{:x}", Sha256::digest(bytes))
}

/// Rebuild the graph document from a bundle. Deterministic apart from the injected `built_at`.
pub fn build(bundle: &Bundle, built_at: &str) -> Result<GraphDoc, LoadError> {
    if bundle.contract != BUNDLE_CONTRACT {
        return Err(LoadError::Contract(bundle.contract.clone()));
    }
    let mut seen = BTreeSet::new();
    if let Some(r) = bundle
        .repositories
        .iter()
        .find(|r| !seen.insert(r.repository_id.as_str()))
    {
        return Err(LoadError::Duplicate(r.repository_id.clone()));
    }
    for r in &bundle.repositories {
        let mut paths = BTreeSet::new();
        if let Some(f) = r.manifests.iter().find(|f| !paths.insert(f.path.as_str())) {
            return Err(LoadError::DuplicateManifest(
                r.repository_id.clone(),
                f.path.clone(),
            ));
        }
    }
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "impact-bundle".into(),
    };
    let inventories: Vec<(&str, Inventory)> = bundle
        .repositories
        .iter()
        .map(|r| {
            let inv =
                inventory_repository(r, &scope, &r.repository_id, &r.commit, &r.paths, LIMITS);
            (r.repository_id.as_str(), inv)
        })
        .collect();
    let inputs: Vec<(&str, &Inventory)> = inventories.iter().map(|(id, i)| (*id, i)).collect();
    let graph = Graph::build(&inputs);
    let mut repositories: Vec<Stamp> = bundle
        .repositories
        .iter()
        .map(|r| Stamp {
            repository_id: r.repository_id.clone(),
            commit: r.commit.clone(),
            complete: !graph.incomplete().contains(&r.repository_id)
                && graph.commits().contains_key(&r.repository_id),
        })
        .collect();
    repositories.sort_by(|a, b| a.repository_id.cmp(&b.repository_id));
    let nodes: Vec<NodeRec> = graph
        .nodes()
        .map(|(id, path)| NodeRec {
            repository_id: id.repository_id.clone(),
            package: id.package.clone(),
            path: path.into(),
        })
        .collect();
    let edges = graph.edges().to_vec();
    Ok(GraphDoc {
        contract: GRAPH_CONTRACT.into(),
        analyzer: ANALYZER.into(),
        built_at: built_at.into(),
        digest: digest(&repositories, &nodes, &edges),
        repositories,
        nodes,
        edges,
    })
}

impl GraphDoc {
    /// Check contract and digest, then rebuild the in-memory graph. A foreign contract or an edited
    /// file is refused, never upgraded or trusted (D21).
    pub fn graph(&self) -> Result<Graph, LoadError> {
        if self.contract != GRAPH_CONTRACT {
            return Err(LoadError::Contract(self.contract.clone()));
        }
        if self.digest != digest(&self.repositories, &self.nodes, &self.edges) {
            return Err(LoadError::Digest);
        }
        let nodes = self
            .nodes
            .iter()
            .map(|n| {
                let id = NodeId {
                    repository_id: n.repository_id.clone(),
                    package: n.package.clone(),
                };
                (id, n.path.clone())
            })
            .collect();
        let commits = self
            .repositories
            .iter()
            .map(|s| (s.repository_id.clone(), s.commit.clone()))
            .collect();
        let incomplete = self
            .repositories
            .iter()
            .filter(|s| !s.complete)
            .map(|s| s.repository_id.clone())
            .collect();
        Ok(Graph::from_parts(
            nodes,
            self.edges.clone(),
            commits,
            incomplete,
        ))
    }
}

/// The part of a graph a reader may see: repositories outside `allow` vanish with their nodes and every
/// edge touching them, and the digest is recomputed, so nothing of a hidden repository is counted or
/// hinted at (D43). The input must already be verified.
pub fn restrict(doc: &GraphDoc, allow: &dyn Fn(&str) -> bool) -> GraphDoc {
    let repositories: Vec<Stamp> = doc
        .repositories
        .iter()
        .filter(|s| allow(&s.repository_id))
        .cloned()
        .collect();
    let nodes: Vec<NodeRec> = doc
        .nodes
        .iter()
        .filter(|n| allow(&n.repository_id))
        .cloned()
        .collect();
    let edges = visible_edges(&doc.edges, allow);
    GraphDoc {
        digest: digest(&repositories, &nodes, &edges),
        repositories,
        nodes,
        edges,
        ..doc.clone()
    }
}

/// Edges of the readable repositories as a graph built without the hidden ones would have them. A name
/// match that resolved only to hidden packages was an external dependency there, so it becomes one
/// again; otherwise the digest would change with hidden-only package names (D43).
fn visible_edges(edges: &[Edge], allow: &dyn Fn(&str) -> bool) -> Vec<Edge> {
    use crate::depgraph::{Basis, Target};
    let mut kept: Vec<Edge> = Vec::new();
    let mut hidden_names: Vec<Edge> = Vec::new();
    for e in edges.iter().filter(|e| allow(&e.from.repository_id)) {
        match &e.to {
            Target::Node(n) if !allow(&n.repository_id) => {
                if e.basis == Basis::NameMatch {
                    hidden_names.push(Edge {
                        to: Target::External(n.package.clone()),
                        ..e.clone()
                    });
                }
            }
            _ => kept.push(e.clone()),
        }
    }
    // Same declaration (source line, kind, condition): keep the external form only when no readable
    // package of that name remains to take its place.
    for ext in hidden_names {
        let same = |k: &Edge| {
            k.from == ext.from
                && k.path == ext.path
                && k.line == ext.line
                && k.kind == ext.kind
                && k.cfg == ext.cfg
                && k.basis == ext.basis
        };
        if !kept.iter().any(same) {
            kept.push(ext);
        }
    }
    kept.sort();
    kept.dedup();
    kept
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Dependents,
    Dependencies,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    /// Built at the caller's current commit.
    Fresh,
    /// Built at another commit than the caller's current one.
    Stale,
    /// The caller gave no current commit for this repository, so freshness is not known.
    Unchecked,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Built {
    pub repository_id: String,
    pub commit: String,
    pub complete: bool,
    pub freshness: Freshness,
    /// The caller's current commit, present only when it differs from `commit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Hit {
    pub repository_id: String,
    pub package: String,
    /// Every edge is observed (path); otherwise only a possible dependent or dependency.
    pub certain: bool,
    pub via: Vec<Edge>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Answer {
    pub contract: &'static str,
    pub graph_digest: String,
    pub built_at: String,
    pub built_from: Vec<Built>,
    pub reached: Vec<Hit>,
    /// Repositories whose answer cannot be trusted as complete: gaps, stale or unchecked commits,
    /// or named by the caller but absent from the graph. Non-empty means impact is unknown.
    pub unknown_repositories: Vec<String>,
    pub complete: bool,
}

fn hits(reached: Vec<Reached>) -> Vec<Hit> {
    reached
        .into_iter()
        .map(|r| Hit {
            repository_id: r.node.repository_id,
            package: r.node.package,
            certain: r.certain,
            via: r.via,
        })
        .collect()
}

#[derive(Debug, Eq, PartialEq)]
pub enum QueryError {
    Load(LoadError),
    UnknownPackage(NodeId),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Load(e) => e.fmt(f),
            Self::UnknownPackage(n) => {
                write!(
                    f,
                    "unknown package {} in repository {}",
                    n.package, n.repository_id
                )
            }
        }
    }
}
impl std::error::Error for QueryError {}

impl From<UnknownPackage> for QueryError {
    fn from(e: UnknownPackage) -> Self {
        Self::UnknownPackage(e.0)
    }
}

/// Answer what depends on `start` (or what it depends on), stamped and freshness-checked against
/// `current` (repository id to current commit). Unknown package is an error, never an empty answer.
pub fn query(
    doc: &GraphDoc,
    start: &NodeId,
    direction: Direction,
    current: &BTreeMap<String, String>,
) -> Result<Answer, QueryError> {
    let graph = doc.graph().map_err(QueryError::Load)?;
    let built_from: Vec<Built> = doc
        .repositories
        .iter()
        .map(|s| {
            let seen = current.get(&s.repository_id);
            let freshness = match seen {
                None => Freshness::Unchecked,
                Some(c) if *c == s.commit => Freshness::Fresh,
                Some(_) => Freshness::Stale,
            };
            Built {
                repository_id: s.repository_id.clone(),
                commit: s.commit.clone(),
                complete: s.complete,
                freshness,
                current: seen.filter(|c| **c != s.commit).cloned(),
            }
        })
        .collect();
    let mut unknown: BTreeSet<String> = built_from
        .iter()
        .filter(|b| !b.complete || b.freshness != Freshness::Fresh)
        .map(|b| b.repository_id.clone())
        .collect();
    // A repository the caller names that was never built may hold a dependency or dependent (both directions).
    unknown.extend(
        current
            .keys()
            .filter(|r| !doc.repositories.iter().any(|s| &s.repository_id == *r))
            .cloned(),
    );
    let reached = match direction {
        Direction::Dependents => {
            let impact = graph.impact(start, current)?;
            unknown.extend(impact.unknown_repositories);
            impact.reached
        }
        Direction::Dependencies => graph.dependencies(start)?,
    };
    Ok(Answer {
        contract: "portfolio-impact-query-v1",
        graph_digest: doc.digest.clone(),
        built_at: doc.built_at.clone(),
        built_from,
        reached: hits(reached),
        complete: unknown.is_empty(),
        unknown_repositories: unknown.into_iter().collect(),
    })
}
