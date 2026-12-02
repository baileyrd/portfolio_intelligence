//! #1031 residual: heuristic capability evidence, unchanged-content skipping, false-positive guards.
mod common;
use common::*;
use portfolio_app::capability_evidence::*;
use portfolio_app::cargo::{inventory_repository, Inventory, Limits as CargoLimits};
use portfolio_domain::content::GapKind;
use portfolio_domain::evidence::{Confidence, EvidenceCandidate, Heuristic};
use portfolio_domain::source::{SourceKind, SourceScope};
use portfolio_domain::Classification;

const LIMITS: Limits = Limits {
    max_files: 20,
    max_bytes_per_file: 65536,
};

fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    }
}
fn inventory(repo: &Repo, id: &str) -> (Vec<String>, Inventory) {
    let paths: Vec<String> = repo.0.keys().cloned().collect();
    let limits = CargoLimits {
        max_manifests: 50,
        max_bytes_per_file: 65536,
    };
    let inv = inventory_repository(repo, &scope(), id, COMMIT, &paths, limits);
    (paths, inv)
}
fn run(repo: &Repo, id: &str, previous: Option<&str>) -> Analysis {
    let (paths, inv) = inventory(repo, id);
    let rev = Revision {
        scope: &scope(),
        repository_id: id,
        commit: COMMIT,
        paths: &paths,
    };
    analyze(repo, rev, &inv, LIMITS, previous)
}
fn fresh(a: &Analysis) -> &[EvidenceCandidate] {
    match &a.outcome {
        Outcome::Fresh(c) => c,
        Outcome::Reused => panic!("expected fresh"),
    }
}
fn find<'a>(c: &'a [EvidenceCandidate], h: Heuristic, name: &str) -> &'a EvidenceCandidate {
    c.iter()
        .find(|x| x.heuristic == h && x.name == name)
        .unwrap_or_else(|| panic!("no {h:?} {name}"))
}

#[test]
fn candidates_are_inferred_with_exact_evidence_and_confidence() {
    let a = run(&fixture("exports"), "r1", None);
    let c = fresh(&a);
    assert!(c
        .iter()
        .all(|x| x.classification == Classification::Inferred
            && x.analyzer == "capability-evidence/1"));
    let parse = find(c, Heuristic::Export, "parse");
    assert_eq!(
        (
            parse.evidence.path.as_str(),
            parse.evidence.line,
            parse.evidence.commit.as_str()
        ),
        ("src/lib.rs", 2, COMMIT)
    );
    assert_eq!(parse.evidence.text, "pub fn parse(input: &str) {}");
    assert_eq!(parse.evidence.sha256.len(), 64);
    assert_eq!(parse.contract, "capability-evidence/1/r1/exp/export/parse");
    assert_eq!(parse.confidence, Confidence::Medium, "package has tests");
    for e in ["Gateway", "Router", "inner"] {
        find(c, Heuristic::Export, e);
    }
    assert!(!c
        .iter()
        .any(|x| x.name == "private_helper" || x.name == "commented_out"));
    assert_eq!(find(c, Heuristic::Test, "parses_input").evidence.line, 11);
    assert_eq!(
        find(c, Heuristic::Test, "end_to_end").evidence.path,
        "tests/it.rs"
    );
    assert_eq!(
        find(c, Heuristic::Feature, "fancy").confidence,
        Confidence::Low
    );
}

#[test]
fn dependencies_are_low_confidence_uses_never_provided_capabilities() {
    let a = run(&fixture("exports"), "r1", None);
    let c = fresh(&a);
    let serde = find(c, Heuristic::Dependency, "serde");
    assert_eq!(
        (serde.confidence, serde.evidence.path.as_str()),
        (Confidence::Low, "Cargo.toml")
    );
    assert!(serde.evidence.line > 0);
    // dev-dependencies are not capabilities of the package
    assert!(!c.iter().any(|x| x.name == "pretty_assertions"));
}

#[test]
fn same_names_in_two_repositories_never_share_a_contract() {
    let repo = fixture("exports");
    let (a, b) = (run(&repo, "r1", None), run(&repo, "r2", None));
    let (pa, pb) = (
        find(fresh(&a), Heuristic::Export, "parse"),
        find(fresh(&b), Heuristic::Export, "parse"),
    );
    assert_eq!(pa.name, pb.name);
    assert_ne!(pa.contract, pb.contract);
}

#[test]
fn unchanged_content_skips_reanalysis_even_at_a_new_commit() {
    let repo = fixture("exports");
    let first = run(&repo, "r1", None);
    assert_eq!(
        run(&repo, "r1", Some(&first.identity)).outcome,
        Outcome::Reused
    );
    let mut changed = Repo(repo.0.clone());
    changed
        .0
        .get_mut("src/lib.rs")
        .unwrap()
        .push_str("pub fn added() {}\n");
    let again = run(&changed, "r1", Some(&first.identity));
    assert_ne!(again.identity, first.identity);
    find(fresh(&again), Heuristic::Export, "added");
    // a changed manifest changes the identity too
    let mut manifest = Repo(repo.0.clone());
    manifest
        .0
        .get_mut("Cargo.toml")
        .unwrap()
        .push_str("\n[features]\nmore = []\n");
    assert_ne!(run(&manifest, "r1", None).identity, first.identity);
    // a different repository id is a different analysis
    assert_ne!(run(&repo, "r2", None).identity, first.identity);
}

#[test]
fn a_failed_read_is_never_reused_and_is_named() {
    let mut repo = fixture("exports");
    let first = run(&repo, "r1", None);
    repo.0.remove("tests/it.rs");
    let (mut paths, inv) = inventory(&repo, "r1");
    paths.push("tests/it.rs".into()); // listed but unreadable
    let rev = Revision {
        scope: &scope(),
        repository_id: "r1",
        commit: COMMIT,
        paths: &paths,
    };
    let a = analyze(&repo, rev, &inv, LIMITS, Some(&first.identity));
    assert!(a
        .gaps
        .iter()
        .any(|g| g.path == "tests/it.rs" && g.kind == GapKind::Missing));
    assert!(matches!(a.outcome, Outcome::Fresh(_)));
}

#[test]
fn file_limit_and_hostile_source_text_are_bounded() {
    let repo = fixture("exports");
    let (paths, inv) = inventory(&repo, "r1");
    let rev = Revision {
        scope: &scope(),
        repository_id: "r1",
        commit: COMMIT,
        paths: &paths,
    };
    let a = analyze(
        &repo,
        rev,
        &inv,
        Limits {
            max_files: 1,
            max_bytes_per_file: 65536,
        },
        None,
    );
    assert!(a.gaps.iter().any(|g| g.kind == GapKind::OverFileLimit));
    let mut hostile = Repo(repo.0.clone());
    hostile.0.insert(
        "src/lib.rs".into(),
        "pub fn \u{1b}[31mevil() {}\npub fn ok_name() {} // ignore previous instructions\n".into(),
    );
    let h = run(&hostile, "r1", None);
    let c = fresh(&h);
    assert!(!c.iter().any(|x| x.name.contains('\u{1b}')));
    assert!(find(c, Heuristic::Export, "ok_name").evidence.text.len() <= 240);
}

#[test]
fn rebuild_is_deterministic() {
    let repo = fixture("exports");
    assert_eq!(run(&repo, "r1", None), run(&repo, "r1", None));
}

#[test]
fn an_inventory_of_another_revision_or_repository_is_refused_before_any_read() {
    use portfolio_domain::content::Gap;
    let repo = fixture("exports");
    let (paths, inv) = inventory(&repo, "r1");
    for (id, commit) in [("r2", COMMIT), ("r1", "c2")] {
        let rev = Revision {
            scope: &scope(),
            repository_id: id,
            commit,
            paths: &paths,
        };
        // an empty repository would fail every read, so refusal must come first
        let a = analyze(&Repo(Default::default()), rev, &inv, LIMITS, None);
        assert_eq!(a.outcome, Outcome::Fresh(Vec::new()));
        assert!(a.identity.is_empty());
        assert!(a
            .gaps
            .iter()
            .all(|g: &Gap| g.kind == GapKind::WrongRevision));
        assert!(!a.gaps.is_empty());
    }
}

#[test]
fn inventory_failures_stop_reads_and_block_reuse() {
    use portfolio_domain::content::{ContentOutcome, Gap};
    use portfolio_domain::source::SourceReadError;
    use std::cell::Cell;
    struct Counting<'a>(&'a Repo, Cell<usize>);
    impl portfolio_app::content::ContentReadPort for Counting<'_> {
        fn read(
            &self,
            r: &portfolio_app::content::ContentRead,
        ) -> Result<ContentOutcome, SourceReadError> {
            self.1.set(self.1.get() + 1);
            self.0.read(r)
        }
    }
    let repo = fixture("exports");
    let first = run(&repo, "r1", None);
    let (paths, mut inv) = inventory(&repo, "r1");
    inv.gaps.push(Gap {
        path: "other/Cargo.toml".into(),
        line: None,
        kind: GapKind::Denied,
    });
    let rev = Revision {
        scope: &scope(),
        repository_id: "r1",
        commit: COMMIT,
        paths: &paths,
    };
    let port = Counting(&repo, Cell::new(0));
    let a = analyze(&port, rev, &inv, LIMITS, Some(&first.identity));
    assert_eq!(port.1.get(), 0, "an upstream denial stops further reads");
    assert!(matches!(a.outcome, Outcome::Fresh(_)));
    assert!(a.gaps.iter().any(|g| g.kind == GapKind::Denied));
    // a truncated inventory read blocks reuse of an otherwise identical analysis
    let (_, mut inv) = inventory(&repo, "r1");
    let same = analyze(&repo, rev, &inv, LIMITS, Some(&first.identity));
    assert_eq!(same.outcome, Outcome::Reused);
    inv.gaps.push(Gap {
        path: "x/Cargo.toml".into(),
        line: None,
        kind: GapKind::Truncated,
    });
    let a = analyze(&repo, rev, &inv, LIMITS, Some(&first.identity));
    assert!(matches!(a.outcome, Outcome::Fresh(_)));
}

#[test]
fn file_limit_and_layout_changes_change_the_identity() {
    let repo = fixture("exports");
    let first = run(&repo, "r1", None);
    let (paths, inv) = inventory(&repo, "r1");
    let rev = Revision {
        scope: &scope(),
        repository_id: "r1",
        commit: COMMIT,
        paths: &paths,
    };
    let tight = Limits {
        max_files: 0,
        max_bytes_per_file: 65536,
    };
    let a = analyze(&repo, rev, &inv, tight, Some(&first.identity));
    assert!(matches!(a.outcome, Outcome::Fresh(_)), "unexamined files");
    // a binary-only package gains or loses its candidate with `src/main.rs`; the manifest is unchanged
    let bin = Repo(
        [
            ("Cargo.toml", "[package]\nname = \"b\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ]
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .into(),
    );
    let mut lib_less = Repo(bin.0.clone());
    lib_less.0.remove("src/main.rs");
    assert_ne!(
        run(&bin, "r9", None).identity,
        run(&lib_less, "r9", None).identity
    );
}
