//! Bounded, revision-pinned capability evidence over a Cargo inventory (#1031 residual, D81).
//!
//! Reads only `src/lib.rs` and `tests/*.rs` of inventoried packages at one exact commit. Results are
//! heuristic candidates (see [`portfolio_domain::evidence`]); unchanged content is not re-derived.
use crate::cargo::Inventory;
use crate::content::{read_file, ContentReadPort};
use portfolio_domain::cargo::join;
use portfolio_domain::content::{bound_gaps, gap, Gap, GapKind};
use portfolio_domain::evidence::{derive, scan, EvidenceCandidate, Scanned, ANALYZER};
use portfolio_domain::source::SourceScope;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_files: usize,
    pub max_bytes_per_file: usize,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    /// Same analyzer, same content hashes and no failed read: the previous result still stands.
    Reused,
    Fresh(Vec<EvidenceCandidate>),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Analysis {
    /// Hex digest of the analyzer identity and every input hash; pass it back as `previous`.
    pub identity: String,
    pub outcome: Outcome,
    /// What could not be established. Not evidence of absence.
    pub gaps: Vec<Gap>,
}

/// Source files to read: each package's `src/lib.rs` and `tests/*.rs`, sorted. Returns (paths, over-limit gaps).
fn select(inv: &Inventory, paths: &[String], max_files: usize) -> (Vec<String>, Vec<Gap>) {
    let mut want: Vec<String> = Vec::new();
    for m in inv.manifests.iter().filter(|m| m.package.is_some()) {
        let lib = join(&m.dir, "src/lib.rs").unwrap_or_default();
        let tests = join(&m.dir, "tests").unwrap_or_default();
        want.extend(
            paths
                .iter()
                .filter(|p| {
                    **p == lib || (p.starts_with(&format!("{tests}/")) && p.ends_with(".rs"))
                })
                .cloned(),
        );
    }
    want.sort();
    want.dedup();
    let gaps = want
        .iter()
        .skip(max_files)
        .map(|p| gap(p, None, GapKind::OverFileLimit))
        .collect();
    want.truncate(max_files);
    (want, gaps)
}

/// One repository at one exact commit, with the caller's tree listing for it.
#[derive(Clone, Copy, Debug)]
pub struct Revision<'a> {
    pub scope: &'a SourceScope,
    pub repository_id: &'a str,
    pub commit: &'a str,
    pub paths: &'a [String],
}

/// Read, scan and derive. `previous` is an earlier [`Analysis::identity`]; when it matches, nothing is derived.
pub fn analyze(
    port: &impl ContentReadPort,
    rev: Revision,
    inv: &Inventory,
    limits: Limits,
    previous: Option<&str>,
) -> Analysis {
    let Revision {
        scope,
        repository_id,
        commit,
        paths,
    } = rev;
    let (selected, mut gaps) = select(inv, paths, limits.max_files);
    let (mut scanned, mut refused): (Vec<Scanned>, bool) = (Vec::new(), false);
    for path in &selected {
        if refused {
            gaps.push(gap(path, None, GapKind::Denied));
            continue;
        }
        match read_file(
            port,
            scope,
            repository_id,
            commit,
            path,
            limits.max_bytes_per_file,
        ) {
            Ok(f) => scanned.push(scan(
                path,
                &f.blob_id,
                &f.text,
                path.ends_with("src/lib.rs"),
            )),
            Err(kind) => {
                gaps.push(gap(path, None, kind));
                refused = kind == GapKind::Denied;
            }
        }
    }
    let failed = gaps.iter().any(|g| g.kind.is_failure());
    let mut h = Sha256::new();
    h.update(format!("{ANALYZER}\n{repository_id}\n"));
    let mut inputs: Vec<(&str, &str)> = inv
        .manifests
        .iter()
        .map(|m| (m.provenance.path.as_str(), m.provenance.sha256.as_str()))
        .chain(scanned.iter().map(|s| (s.path.as_str(), s.sha256.as_str())))
        .collect();
    inputs.sort();
    for (p, s) in inputs {
        h.update(format!("{p}:{s}\n"));
    }
    for g in gaps.iter().filter(|g| g.kind.is_failure()) {
        h.update(format!("!{}:{:?}\n", g.path, g.kind));
    }
    let identity = format!("{:x}", h.finalize());
    let outcome = if !failed && previous == Some(identity.as_str()) {
        Outcome::Reused
    } else {
        Outcome::Fresh(derive(&inv.manifests, &scanned, commit))
    };
    Analysis {
        identity,
        outcome,
        gaps: bound_gaps(gaps),
    }
}
