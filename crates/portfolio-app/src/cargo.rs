//! Bounded, revision-pinned Cargo manifest inventory over a content-read port (#1029, D81).
//!
//! Reads only `Cargo.toml` files named in the caller's tree listing, at one exact commit. Nothing is
//! cloned or executed, so build scripts and proc macros never run.
use crate::content::{read_file, ContentReadPort};
use portfolio_domain::cargo::{layout, member_matches, parse_manifest, DepSource, Manifest};
use portfolio_domain::content::{bound_gaps, gap, Gap, GapKind};
use portfolio_domain::source::SourceScope;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_manifests: usize,
    pub max_bytes_per_file: usize,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Inventory {
    /// Sorted by path.
    pub manifests: Vec<Manifest>,
    /// Everything that could not be established. Not evidence of absence.
    pub gaps: Vec<Gap>,
}

/// `Cargo.toml` paths of the listing: safe, exact file name, sorted. Unsafe paths are gaps.
fn select(paths: &[String]) -> (Vec<&str>, Vec<Gap>) {
    let (mut picked, mut gaps) = (Vec::new(), Vec::new());
    for p in paths {
        if p.rsplit('/').next() != Some("Cargo.toml") {
            continue;
        }
        match portfolio_domain::cargo::join("", p) {
            Some(n) if n == *p => picked.push(p.as_str()),
            _ => gaps.push(gap(p, None, GapKind::UnsafePath)),
        }
    }
    picked.sort();
    picked.dedup();
    (picked, gaps)
}

/// Read and parse every selected manifest. A workspace member that names no manifest in the listing,
/// and a path dependency to a directory with none, are `missing` gaps rather than silent edges.
pub fn inventory_repository(
    port: &impl ContentReadPort,
    scope: &SourceScope,
    repository_id: &str,
    commit: &str,
    paths: &[String],
    limits: Limits,
) -> Inventory {
    let (selected, mut gaps) = select(paths);
    for p in selected.iter().skip(limits.max_manifests) {
        gaps.push(gap(p, None, GapKind::OverFileLimit));
    }
    let mut manifests = Vec::new();
    let mut refused = false;
    for path in selected.into_iter().take(limits.max_manifests) {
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
            Ok(file) => {
                let (mut m, g) = parse_manifest(&file);
                m.layout = layout(&m.dir, paths);
                manifests.push(m);
                gaps.extend(g);
            }
            Err(kind) => {
                gaps.push(gap(path, None, kind));
                refused = kind == GapKind::Denied;
            }
        }
    }
    gaps.extend(dangling(&manifests, paths));
    Inventory {
        manifests,
        gaps: bound_gaps(gaps),
    }
}

/// Members and path dependencies whose target directory has no manifest in the listing.
fn dangling(manifests: &[Manifest], paths: &[String]) -> Vec<Gap> {
    let has = |dir: &str| {
        let want = if dir.is_empty() {
            "Cargo.toml".into()
        } else {
            format!("{dir}/Cargo.toml")
        };
        paths.contains(&want)
    };
    let dirs: Vec<&str> = paths
        .iter()
        .filter_map(|p| p.strip_suffix("/Cargo.toml"))
        .collect();
    let mut gaps = Vec::new();
    for m in manifests {
        for member in &m.members {
            let base = m.dir.as_str();
            let joined = portfolio_domain::cargo::join(base, member).unwrap_or_default();
            if !dirs.iter().any(|d| member_matches(&joined, d)) {
                gaps.push(gap(&m.provenance.path, None, GapKind::Missing));
            }
        }
        for d in &m.deps {
            if let DepSource::Path(dir) = &d.source {
                if !has(dir) {
                    gaps.push(gap(&m.provenance.path, Some(d.line), GapKind::Missing));
                }
            }
        }
    }
    gaps
}
