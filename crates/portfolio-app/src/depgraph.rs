//! Derived, rebuildable dependency and impact graph over Cargo inventories (#1030).
//!
//! Edges are *structural* dependencies read from manifests; they are not verified functional
//! equivalence (D10) and say nothing about what to build, run, schedule or merge (D1, D9). A path
//! dependency is `observed`; a name match to a package in another repository is only `inferred`.
//! Anything missing, cyclic, stale or incomplete is reported as unknown, never as "no impact".
use crate::cargo::Inventory;
use portfolio_domain::cargo::{DepKind, DepSource, Manifest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NodeId {
    pub repository_id: String,
    pub package: String,
}

/// Why an edge exists, which bounds how far it can be trusted.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// `path = ".."` (directly, or through `[workspace.dependencies]`) to a manifest in the same repository.
    Path,
    /// Registry/git dependency whose package name equals a package in another repository.
    NameMatch,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Node(NodeId),
    /// A package outside the portfolio (for example from crates.io).
    External(String),
    /// A path dependency whose directory has no package in the inventory.
    Missing(String),
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: NodeId,
    pub to: Target,
    pub basis: Basis,
    pub kind: DepKind,
    /// `[target.X.dependencies]` condition, as written.
    pub cfg: Option<String>,
    /// Optional dependencies are kept: whether a feature enables them is not evaluated.
    pub optional: bool,
    pub commit: String,
    pub path: String,
    pub line: u32,
}

/// One package reached by a traversal, with the shortest edge chain that reaches it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reached {
    pub node: NodeId,
    pub via: Vec<Edge>,
    /// Every edge on `via` is `observed` (path); otherwise the node is only a possible dependent.
    pub certain: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Impact {
    pub reached: Vec<Reached>,
    /// Repositories whose answer cannot be trusted as complete: inventory gaps, a commit that is
    /// not the current one, or a duplicate package name. A non-empty set means "unknown impact".
    pub unknown_repositories: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnknownPackage(pub NodeId);

#[derive(Debug, Default)]
pub struct Graph {
    nodes: BTreeMap<NodeId, String>,
    edges: Vec<Edge>,
    commits: BTreeMap<String, String>,
    incomplete: BTreeSet<String>,
}

fn node_id(m: &Manifest) -> Option<NodeId> {
    Some(NodeId {
        repository_id: m.repository_id.clone(),
        package: m.package.clone()?,
    })
}

impl Graph {
    /// Rebuild from inventories, one per repository. Deterministic: the same inputs give an equal graph.
    pub fn build(inputs: &[(&str, &Inventory)]) -> Self {
        let mut g = Graph::default();
        for (repo, inv) in inputs {
            if !inv.gaps.is_empty() {
                g.incomplete.insert((*repo).into());
            }
            for m in &inv.manifests {
                g.commits
                    .insert((*repo).into(), m.provenance.commit.clone());
                if let Some(id) = node_id(m) {
                    if g.nodes.insert(id, m.provenance.path.clone()).is_some() {
                        g.incomplete.insert((*repo).into());
                    }
                }
            }
        }
        for (repo, inv) in inputs {
            for m in &inv.manifests {
                g.add_edges(repo, m, &inv.manifests);
            }
        }
        g.edges.sort();
        g.edges.dedup();
        g
    }

    fn add_edges(&mut self, repo: &str, m: &Manifest, all: &[Manifest]) {
        let Some(from) = node_id(m) else { return };
        for d in m.deps.iter().filter(|d| !d.workspace_decl) {
            let (source, package) = match &d.source {
                DepSource::Inherited => {
                    inherited(m, all, &d.name).unwrap_or((DepSource::Unknown, d.package.clone()))
                }
                s => (s.clone(), d.package.clone()),
            };
            let (basis, targets) = match source {
                DepSource::Path(dir) => (Basis::Path, vec![self.at_dir(repo, &dir)]),
                DepSource::Registry | DepSource::Git(_) => {
                    (Basis::NameMatch, self.by_name(repo, &package))
                }
                // No usable source: the edge is kept so the dependency is not silently lost.
                // The repository is marked incomplete so impact reports it as unknown, never as "no dependents".
                DepSource::Unknown | DepSource::Unsafe | DepSource::Inherited => {
                    self.incomplete.insert(repo.into());
                    (Basis::Path, vec![Target::Missing(d.name.clone())])
                }
            };
            for to in targets {
                self.edges.push(Edge {
                    from: from.clone(),
                    to,
                    basis,
                    kind: d.kind,
                    cfg: d.target.clone(),
                    optional: d.optional,
                    commit: m.provenance.commit.clone(),
                    path: m.provenance.path.clone(),
                    line: d.line,
                });
            }
        }
    }

    fn at_dir(&self, repo: &str, dir: &str) -> Target {
        let want = if dir.is_empty() {
            "Cargo.toml".to_string()
        } else {
            format!("{dir}/Cargo.toml")
        };
        self.nodes
            .iter()
            .find(|(id, p)| id.repository_id == repo && **p == want)
            .map_or_else(
                || Target::Missing(dir.into()),
                |(id, _)| Target::Node(id.clone()),
            )
    }

    /// Packages of that name in *other* repositories (all of them when ambiguous: a safe superset),
    /// else an external package.
    fn by_name(&self, repo: &str, package: &str) -> Vec<Target> {
        let found: Vec<Target> = self
            .nodes
            .keys()
            .filter(|id| id.package == package && id.repository_id != repo)
            .map(|id| Target::Node(id.clone()))
            .collect();
        if found.is_empty() {
            vec![Target::External(package.into())]
        } else {
            found
        }
    }

    pub fn nodes(&self) -> impl Iterator<Item = (&NodeId, &str)> {
        self.nodes.iter().map(|(id, path)| (id, path.as_str()))
    }
    /// Commit each inventoried repository was read at.
    pub fn commits(&self) -> &BTreeMap<String, String> {
        &self.commits
    }
    /// Repositories whose inventory has gaps or duplicate package names.
    pub fn incomplete(&self) -> &BTreeSet<String> {
        &self.incomplete
    }
    /// Reassemble a persisted graph. Edges are re-sorted so the result equals a fresh build.
    pub fn from_parts(
        nodes: BTreeMap<NodeId, String>,
        mut edges: Vec<Edge>,
        commits: BTreeMap<String, String>,
        incomplete: BTreeSet<String>,
    ) -> Self {
        edges.sort();
        edges.dedup();
        Graph {
            nodes,
            edges,
            commits,
            incomplete,
        }
    }
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Everything `start` depends on, transitively, within the portfolio. Cycle-safe.
    pub fn dependencies(&self, start: &NodeId) -> Result<Vec<Reached>, UnknownPackage> {
        self.walk(start, false)
    }

    /// Structural dependents of `changed`, transitively, and what could not be established.
    /// `current` maps repository id to its current commit; a repository inventoried at another
    /// commit, or missing from `current`, is unknown. No scheduling or merge output.
    pub fn impact(
        &self,
        changed: &NodeId,
        current: &BTreeMap<String, String>,
    ) -> Result<Impact, UnknownPackage> {
        let reached = self.walk(changed, true)?;
        // Every known repository counts, not only reached ones: an incomplete or stale repository
        // may hold an unobserved dependent that traversal cannot reach.
        let unknown_repositories = self
            .commits
            .keys()
            .chain(&self.incomplete)
            .chain(current.keys())
            .chain([&changed.repository_id])
            .filter(|r| self.incomplete.contains(*r) || current.get(*r) != self.commits.get(*r))
            .cloned()
            .collect();
        Ok(Impact {
            reached,
            unknown_repositories,
        })
    }

    fn walk(&self, start: &NodeId, reverse: bool) -> Result<Vec<Reached>, UnknownPackage> {
        if !self.nodes.contains_key(start) {
            return Err(UnknownPackage(start.clone()));
        }
        let mut seen = BTreeSet::from([start.clone()]);
        let mut out = Vec::new();
        let mut queue = VecDeque::from([(start.clone(), Vec::<Edge>::new())]);
        while let Some((at, via)) = queue.pop_front() {
            for e in &self.edges {
                let (here, next) = match (&e.to, reverse) {
                    (Target::Node(to), true) => (to, &e.from),
                    (Target::Node(to), false) => (&e.from, to),
                    _ => continue,
                };
                if *here != at || !seen.insert(next.clone()) {
                    continue;
                }
                let mut path = via.clone();
                path.push(e.clone());
                out.push(Reached {
                    node: next.clone(),
                    certain: path.iter().all(|x| x.basis == Basis::Path),
                    via: path.clone(),
                });
                queue.push_back((next.clone(), path));
            }
        }
        Ok(out)
    }
}

/// Resolve `name = { workspace = true }` against the nearest enclosing `[workspace.dependencies]`.
fn inherited(m: &Manifest, all: &[Manifest], name: &str) -> Option<(DepSource, String)> {
    all.iter()
        .filter(|w| {
            w.workspace
                && (w.dir.is_empty() || m.dir == w.dir || m.dir.starts_with(&format!("{}/", w.dir)))
        })
        .filter_map(|w| {
            w.deps
                .iter()
                .find(|d| d.workspace_decl && d.name == name)
                .map(|d| (w.dir.len(), d))
        })
        .max_by_key(|(depth, _)| *depth)
        .map(|(_, d)| (d.source.clone(), d.package.clone()))
}
