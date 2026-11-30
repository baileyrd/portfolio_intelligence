//! Heuristic capability evidence from Cargo manifests and selected Rust sources (#1031 residual, D81).
//!
//! Everything here is an `inferred` reading of what manifests and source text *suggest*. A package
//! name, a dependency or a `pub` item is never proof that a capability exists or that two packages
//! are equivalent (D10): the type has no "verified" state, and contract ids are scoped to repository
//! and package so equal names never merge. Source text is untrusted data, never executed (D11).
use crate::cargo::{DepKind, Manifest};
use crate::content::Excerpt;
use crate::Classification;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Analyzer identity and version; also the namespace of every contract id.
pub const ANALYZER: &str = "capability-evidence/1";
const MAX_NAME: usize = 64;
const MAX_EXCERPT: usize = 240;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Heuristic {
    /// A package that exposes a library or binary.
    Package,
    /// A normal dependency: what the package uses, not what it provides.
    Dependency,
    Feature,
    /// A column-0 `pub` item of `src/lib.rs`.
    Export,
    Test,
}

impl Heuristic {
    fn tag(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::Dependency => "dependency",
            Self::Feature => "feature",
            Self::Export => "export",
            Self::Test => "test",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EvidenceCandidate {
    pub repository_id: String,
    pub package: String,
    pub name: String,
    /// `capability-evidence/1/<repository>/<package>/<heuristic>/<name>`: opaque, never shared across repositories.
    pub contract: String,
    pub heuristic: Heuristic,
    pub confidence: Confidence,
    /// Always `Inferred`.
    pub classification: Classification,
    pub evidence: Excerpt,
    pub analyzer: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Export,
    Test,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub name: String,
    pub line: u32,
    pub text: String,
}

/// One Rust source file read at a pinned commit, scanned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scanned {
    pub path: String,
    pub blob_id: String,
    pub sha256: String,
    /// `src/lib.rs`: only its items count as exports.
    pub is_lib: bool,
    pub items: Vec<Item>,
}

fn ident(s: &str) -> Option<&str> {
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(s.len());
    (end > 0 && end <= MAX_NAME).then_some(&s[..end])
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(MAX_EXCERPT)
        .collect()
}

/// Column-0 `pub fn|struct|enum|trait|type|const|static|mod|use` names, and `fn` names after `#[test]`.
/// Line-based and deliberately shallow: comments, strings and macros can fool it, which is why every
/// result is low or medium confidence and never verified.
pub fn scan(path: &str, blob_id: &str, text: &str, is_lib: bool) -> Scanned {
    let mut items = Vec::new();
    let mut pending_test = false;
    for (i, line) in text.lines().enumerate() {
        let n = (i + 1) as u32;
        let t = line.trim_start();
        if t.starts_with("//") {
            continue;
        }
        if t == "#[test]" || t.starts_with("#[tokio::test") {
            pending_test = true;
            continue;
        }
        if t.starts_with("#[") {
            continue;
        }
        let kind_name = if pending_test {
            pending_test = false;
            let rest = t.strip_prefix("async ").unwrap_or(t);
            rest.strip_prefix("fn ")
                .and_then(ident)
                .map(|n| (ItemKind::Test, n))
        } else if is_lib && line.starts_with("pub ") {
            export_name(&line[4..]).map(|n| (ItemKind::Export, n))
        } else {
            None
        };
        if let Some((kind, name)) = kind_name {
            items.push(Item {
                kind,
                name: name.into(),
                line: n,
                text: clean(line),
            });
        }
    }
    Scanned {
        path: path.into(),
        blob_id: blob_id.into(),
        sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
        is_lib,
        items,
    }
}

fn export_name(rest: &str) -> Option<&str> {
    for kw in [
        "fn ", "struct ", "enum ", "trait ", "type ", "const ", "static ", "mod ",
    ] {
        if let Some(r) = rest.strip_prefix(kw) {
            return ident(r);
        }
    }
    // `pub use a::b::Name;` -> the last segment; globs and groups are not read.
    let path = rest.strip_prefix("use ")?.split([';', ' ']).next()?;
    ident(path.rsplit("::").next()?)
}

fn candidate(
    m: &Manifest,
    package: &str,
    h: Heuristic,
    name: &str,
    c: Confidence,
    e: Excerpt,
) -> EvidenceCandidate {
    EvidenceCandidate {
        repository_id: m.repository_id.clone(),
        package: package.into(),
        name: name.into(),
        contract: format!(
            "{ANALYZER}/{}/{package}/{}/{name}",
            m.repository_id,
            h.tag()
        ),
        heuristic: h,
        confidence: c,
        classification: Classification::Inferred,
        evidence: e,
        analyzer: ANALYZER.into(),
    }
}

/// Derive candidates for every package manifest. `sources` are the scanned files of the same repository.
/// Manifest-derived candidates quote a normalized rendering (line 0 = whole file); source-derived
/// ones quote the exact line.
pub fn derive(manifests: &[Manifest], sources: &[Scanned], commit: &str) -> Vec<EvidenceCandidate> {
    let mut out = Vec::new();
    for m in manifests {
        let Some(pkg) = m.package.as_deref() else {
            continue;
        };
        let at = |line: u32, text: String| Excerpt {
            commit: commit.into(),
            path: m.provenance.path.clone(),
            blob_id: m.provenance.blob_id.clone(),
            sha256: m.provenance.sha256.clone(),
            line,
            text,
        };
        let has_tests = m.layout.tests
            || sources.iter().any(|s| {
                owner(manifests, &s.path).is_some_and(|o| o.provenance.path == m.provenance.path)
                    && s.items.iter().any(|i| i.kind == ItemKind::Test)
            });
        if m.layout.lib || !m.layout.bins.is_empty() {
            let conf = Confidence::Medium;
            out.push(candidate(
                m,
                pkg,
                Heuristic::Package,
                pkg,
                conf,
                at(0, clean(&format!("package {pkg}"))),
            ));
        }
        for d in m
            .deps
            .iter()
            .filter(|d| d.kind == DepKind::Normal && !d.workspace_decl)
        {
            out.push(candidate(
                m,
                pkg,
                Heuristic::Dependency,
                &d.package,
                Confidence::Low,
                at(d.line, clean(&format!("dependency {}", d.package))),
            ));
        }
        for (f, _) in &m.features {
            out.push(candidate(
                m,
                pkg,
                Heuristic::Feature,
                f,
                Confidence::Low,
                at(0, clean(&format!("feature {f}"))),
            ));
        }
        for s in sources.iter().filter(|s| {
            owner(manifests, &s.path).is_some_and(|o| o.provenance.path == m.provenance.path)
        }) {
            for i in &s.items {
                let (h, conf) = match i.kind {
                    ItemKind::Export if has_tests => (Heuristic::Export, Confidence::Medium),
                    ItemKind::Export => (Heuristic::Export, Confidence::Low),
                    ItemKind::Test => (Heuristic::Test, Confidence::Medium),
                };
                let e = Excerpt {
                    commit: commit.into(),
                    path: s.path.clone(),
                    blob_id: s.blob_id.clone(),
                    sha256: s.sha256.clone(),
                    line: i.line,
                    text: i.text.clone(),
                };
                out.push(candidate(m, pkg, h, &i.name, conf, e));
            }
        }
    }
    out.sort_by(|a, b| {
        (&a.contract, &a.evidence.path, a.evidence.line).cmp(&(
            &b.contract,
            &b.evidence.path,
            b.evidence.line,
        ))
    });
    out.dedup();
    out
}

/// The manifest owning `path`: the one with the longest directory prefix.
fn owner<'a>(manifests: &'a [Manifest], path: &str) -> Option<&'a Manifest> {
    manifests
        .iter()
        .filter(|m| m.dir.is_empty() || path.starts_with(&format!("{}/", m.dir)))
        .max_by_key(|m| m.dir.len())
}
