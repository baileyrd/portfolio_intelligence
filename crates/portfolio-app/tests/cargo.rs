//! #1029: Cargo inventory over revision-pinned fixture workspaces (`fixtures/cargo/*`).
use portfolio_app::cargo::*;
use portfolio_app::content::{ContentRead, ContentReadPort};
use portfolio_domain::cargo::*;
use portfolio_domain::content::{ContentFile, ContentOutcome, GapKind};
use portfolio_domain::source::{SourceKind, SourceReadError, SourceScope};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const COMMIT: &str = "c1";

/// A fixture directory as one repository at `COMMIT`; the blob id is the path (opaque).
struct Repo(BTreeMap<String, String>);

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_str().unwrap().to_string();
            out.insert(rel, fs::read_to_string(&p).unwrap());
        }
    }
}

fn fixture(name: &str) -> Repo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/cargo")
        .join(name);
    let mut files = BTreeMap::new();
    walk(&root, &root, &mut files);
    Repo(files)
}

impl ContentReadPort for Repo {
    fn read(&self, r: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
        Ok(match self.0.get(r.path) {
            None => ContentOutcome::Missing,
            Some(t) => ContentOutcome::Found {
                file: ContentFile {
                    repository_id: r.repository_id.into(),
                    path: r.path.into(),
                    commit: r.commit.into(),
                    blob_id: format!("blob:{}", r.path),
                    text: t.clone(),
                },
            },
        })
    }
}

fn run(repo: &Repo, id: &str, max_manifests: usize, max_bytes: usize) -> Inventory {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "scope".into(),
    };
    let paths: Vec<String> = repo.0.keys().cloned().collect();
    let limits = Limits {
        max_manifests,
        max_bytes_per_file: max_bytes,
    };
    inventory_repository(repo, &scope, id, COMMIT, &paths, limits)
}

fn manifest<'a>(i: &'a Inventory, path: &str) -> &'a Manifest {
    i.manifests
        .iter()
        .find(|m| m.provenance.path == path)
        .unwrap()
}
fn dep<'a>(m: &'a Manifest, name: &str) -> &'a Dep {
    m.deps
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no dep {name}"))
}
fn gaps(i: &Inventory) -> Vec<(String, Option<u32>, GapKind)> {
    i.gaps
        .iter()
        .map(|g| (g.path.clone(), g.line, g.kind))
        .collect()
}

#[test]
fn virtual_and_nested_workspaces_are_inventoried_with_provenance() {
    let i = run(&fixture("virtual-nested"), "r1", 50, 65536);
    let paths: Vec<_> = i
        .manifests
        .iter()
        .map(|m| m.provenance.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "Cargo.toml",
            "crates/app/Cargo.toml",
            "crates/core/Cargo.toml",
            "nested/Cargo.toml",
            "nested/inner/Cargo.toml",
            "tools/cli/Cargo.toml"
        ]
    );
    let root = manifest(&i, "Cargo.toml");
    assert!(
        root.workspace && root.package.is_none(),
        "virtual root has no package"
    );
    assert_eq!(root.members, ["crates/*", "tools/cli", "tools/ghost"]);
    assert_eq!(root.exclude, ["crates/skip"]);
    assert!(dep(root, "serde").workspace_decl);
    let nested = manifest(&i, "nested/Cargo.toml");
    assert!(nested.workspace && nested.members == ["inner"]);
    let p = &root.provenance;
    assert_eq!(
        (p.commit.as_str(), p.blob_id.as_str(), p.sha256.len()),
        (COMMIT, "blob:Cargo.toml", 64)
    );
    assert!(i
        .manifests
        .iter()
        .all(|m| m.status == portfolio_domain::Status::Observed && m.analyzer == ANALYZER));
}

#[test]
fn path_renamed_and_inherited_dependencies_resolve_to_repository_paths() {
    let i = run(&fixture("virtual-nested"), "r1", 50, 65536);
    let app = manifest(&i, "crates/app/Cargo.toml");
    assert_eq!(
        dep(app, "vn-core").source,
        DepSource::Path("crates/core".into())
    );
    let json = dep(app, "json");
    assert_eq!(
        (json.package.as_str(), &json.source),
        ("serde_json", &DepSource::Registry)
    );
    assert_eq!(dep(app, "pretty_assertions").kind, DepKind::Dev);
    let core = manifest(&i, "crates/core/Cargo.toml");
    assert_eq!(dep(core, "serde").source, DepSource::Inherited);
    let cli = manifest(&i, "tools/cli/Cargo.toml");
    assert_eq!(
        dep(cli, "vn-app").source,
        DepSource::Path("crates/app".into())
    );
    let inner = manifest(&i, "nested/inner/Cargo.toml");
    assert_eq!(
        dep(inner, "vn-core").source,
        DepSource::Path("crates/core".into())
    );
}

#[test]
fn layout_comes_from_the_listing_and_unknowns_are_explicit_gaps() {
    let i = run(&fixture("virtual-nested"), "r1", 50, 65536);
    let app = manifest(&i, "crates/app/Cargo.toml");
    assert_eq!(
        (app.layout.lib, app.layout.bins.as_slice(), app.layout.tests),
        (false, ["main".to_string()].as_slice(), true)
    );
    assert!(manifest(&i, "crates/core/Cargo.toml").layout.lib);
    let g = gaps(&i);
    // member `tools/ghost` has no manifest; `vn-lost` points at a directory with none
    assert!(g.contains(&("Cargo.toml".into(), None, GapKind::Missing)));
    assert!(g.contains(&("nested/inner/Cargo.toml".into(), Some(6), GapKind::Missing)));
    // `../../../escape` leaves the repository: unknown source, never read, named as unsafe
    assert_eq!(
        dep(manifest(&i, "tools/cli/Cargo.toml"), "outside").source,
        DepSource::Unsafe
    );
    assert!(g.contains(&("tools/cli/Cargo.toml".into(), Some(6), GapKind::UnsafePath)));
}

#[test]
fn optional_features_target_edges_git_and_dotted_forms() {
    let i = run(&fixture("deps-zoo"), "r2", 50, 65536);
    let z = manifest(&i, "Cargo.toml");
    assert_eq!(z.package.as_deref(), Some("zoo"));
    assert!(dep(z, "rayon").optional && !dep(z, "serde").optional);
    assert_eq!(
        dep(z, "left-pad").source,
        DepSource::Git("https://example.com/left-pad.git".into())
    );
    assert_eq!(dep(z, "tinyjson").package, "json");
    assert_eq!(
        dep(z, "local").source,
        DepSource::Path("vendor/local".into())
    );
    let t = dep(z, "nested-table");
    assert!(t.optional && t.source == DepSource::Registry);
    assert_eq!(dep(z, "mystery").source, DepSource::Unknown);
    let libc = dep(z, "libc");
    assert_eq!(
        (libc.target.as_deref(), libc.kind),
        (Some("cfg(unix)"), DepKind::Normal)
    );
    let win = dep(z, "winres");
    assert_eq!(
        (win.target.as_deref(), win.kind),
        (Some("x86_64-pc-windows-msvc"), DepKind::Build)
    );
    let extra = z.features.iter().find(|(n, _)| n == "extra").unwrap();
    assert_eq!(extra.1, ["dep:left-pad", "fast"]);
    // a multi-line string is read whole, so its text is never a table or key; the unreadable last line is a gap
    assert!(!z.workspace && z.members.is_empty());
    assert!(!z.deps.iter().any(|d| d.name == "fake-from-string"));
    assert!(i
        .gaps
        .iter()
        .any(|g| g.kind == GapKind::Unsupported && g.line.is_some()));
}

#[test]
fn inventory_is_deterministic_and_content_bound() {
    let repo = fixture("virtual-nested");
    assert_eq!(run(&repo, "r1", 50, 65536), run(&repo, "r1", 50, 65536));
    let mut changed = Repo(repo.0.clone());
    changed
        .0
        .get_mut("crates/core/Cargo.toml")
        .unwrap()
        .push_str("\n# edit\n");
    let (a, b) = (run(&repo, "r1", 50, 65536), run(&changed, "r1", 50, 65536));
    let sha = |i: &Inventory| {
        manifest(i, "crates/core/Cargo.toml")
            .provenance
            .sha256
            .clone()
    };
    assert_ne!(sha(&a), sha(&b));
    assert_eq!(manifest(&a, "Cargo.toml"), manifest(&b, "Cargo.toml"));
}

#[test]
fn bounds_and_failures_are_explicit_gaps() {
    let repo = fixture("virtual-nested");
    let i = run(&repo, "r1", 2, 65536);
    assert_eq!(i.manifests.len(), 2);
    assert_eq!(
        i.gaps
            .iter()
            .filter(|g| g.kind == GapKind::OverFileLimit)
            .count(),
        4
    );
    let i = run(&repo, "r1", 50, 20);
    assert!(i.manifests.is_empty() && i.gaps.iter().any(|g| g.kind == GapKind::Truncated));
    let empty = Repo(BTreeMap::from([("src/lib.rs".into(), String::new())]));
    assert!(run(&empty, "r3", 5, 100).manifests.is_empty());
}

#[test]
fn hostile_manifest_text_is_data_never_followed() {
    let text = "[package]\nname = \"x\"\nbuild = \"build.rs\"\n[dependencies]\nevil = { path = \"/etc\" }\n\
                $(rm -rf /) = 1\nbroken = { version = \n";
    let repo = Repo(BTreeMap::from([
        ("Cargo.toml".into(), text.into()),
        ("build.rs".into(), "panic!()".into()),
    ]));
    let i = run(&repo, "r4", 5, 4096);
    let m = manifest(&i, "Cargo.toml");
    assert_eq!(dep(m, "evil").source, DepSource::Unsafe);
    let g = gaps(&i);
    assert!(g.contains(&("Cargo.toml".into(), Some(5), GapKind::UnsafePath)));
    assert!(g
        .iter()
        .any(|(_, l, k)| *l == Some(6) && *k == GapKind::Unsupported));
    // parsing stops at the first unreadable line: `broken` on line 7 is never read or guessed
    assert!(!g.iter().any(|(_, l, _)| *l == Some(7)));
}

#[test]
fn a_denied_read_stops_further_reads_and_names_each_manifest() {
    struct Deny;
    impl ContentReadPort for Deny {
        fn read(&self, _: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
            Err(SourceReadError::Unauthorized)
        }
    }
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    let paths = vec!["Cargo.toml".to_string(), "a/Cargo.toml".to_string()];
    let limits = Limits {
        max_manifests: 9,
        max_bytes_per_file: 99,
    };
    let i = inventory_repository(&Deny, &scope, "r", COMMIT, &paths, limits);
    assert!(i.manifests.is_empty());
    assert_eq!(
        i.gaps.iter().filter(|g| g.kind == GapKind::Denied).count(),
        2
    );
}
