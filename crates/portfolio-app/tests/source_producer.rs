//! The live source-bundle producer over in-memory ports: no network (#1742, D155, D156).
use portfolio_app::code_graph::{build, MAX_FILE_BYTES};
use portfolio_app::content::*;
use portfolio_app::source_producer::{produce, Limits, ProduceError, MAX_DIRS};
use portfolio_domain::content::{ContentFile, ContentOutcome};
use portfolio_domain::source::{SourceKind, SourceReadError, SourceScope};
use std::{cell::RefCell, collections::BTreeMap};

const COMMIT: &str = "c1";

#[derive(Default)]
struct Repo {
    dirs: BTreeMap<String, Result<ListOutcome, SourceReadError>>,
    files: BTreeMap<String, Result<ContentOutcome, SourceReadError>>,
    reads: RefCell<Vec<String>>,
    lists: RefCell<Vec<String>>,
}
impl TreeListPort for Repo {
    fn list(&self, r: &ListRequest) -> Result<ListOutcome, SourceReadError> {
        self.lists.borrow_mut().push(r.dir.into());
        self.dirs
            .get(r.dir)
            .cloned()
            .unwrap_or(Ok(ListOutcome::Missing))
    }
}
impl ContentReadPort for Repo {
    fn read(&self, r: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
        self.reads.borrow_mut().push(r.path.into());
        assert_eq!(r.max_bytes, MAX_FILE_BYTES);
        self.files
            .get(r.path)
            .cloned()
            .unwrap_or(Ok(ContentOutcome::Missing))
    }
}
fn file(name: &str, size: u64) -> DirEntry {
    DirEntry {
        name: name.into(),
        kind: EntryKind::File { size },
    }
}
fn dir(name: &str) -> DirEntry {
    DirEntry {
        name: name.into(),
        kind: EntryKind::Dir,
    }
}
fn unreadable_dir(name: &str) -> DirEntry {
    DirEntry {
        name: name.into(),
        kind: EntryKind::UnreadableDir,
    }
}
fn odd(name: &str) -> DirEntry {
    DirEntry {
        name: name.into(),
        kind: EntryKind::Unsupported,
    }
}
fn found(path: &str, text: &str) -> Result<ContentOutcome, SourceReadError> {
    Ok(ContentOutcome::Found {
        file: ContentFile {
            repository_id: "7".into(),
            path: path.into(),
            commit: COMMIT.into(),
            blob_id: "b".into(),
            text: text.into(),
        },
    })
}
impl Repo {
    fn dir(mut self, d: &str, entries: Vec<DirEntry>) -> Self {
        self.dirs
            .insert(d.into(), Ok(ListOutcome::Entries(entries)));
        self
    }
    fn file(mut self, p: &str, r: Result<ContentOutcome, SourceReadError>) -> Self {
        self.files.insert(p.into(), r);
        self
    }
}
fn run(r: &Repo) -> Result<portfolio_app::source_producer::Produced, ProduceError> {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    produce(r, r, &scope, "7", COMMIT, Limits::CEILING)
}
fn run_with(
    r: &Repo,
    limits: Limits,
) -> Result<portfolio_app::source_producer::Produced, ProduceError> {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    produce(r, r, &scope, "7", COMMIT, limits)
}
fn happy() -> Repo {
    Repo::default()
        .dir(
            "",
            vec![
                dir("src"),
                dir("target"),
                dir(".git"),
                file("README.md", 4),
                file("build.rs", 9),
            ],
        )
        .dir("src", vec![file("main.rs", 12), file("a.txt", 1), dir("m")])
        .dir("src/m", vec![file("x.rs", 5)])
        .file("build.rs", found("build.rs", "fn b(){}"))
        .file("src/main.rs", found("src/main.rs", "fn main(){}"))
        .file("src/m/x.rs", found("src/m/x.rs", "fn x(){}"))
}

#[test]
fn walks_breadth_first_keeps_only_rust_and_skips_hidden_and_target() {
    let r = happy();
    let out = run(&r).unwrap();
    assert!(out.complete && out.bundle.skipped.is_empty());
    let names: Vec<_> = out.bundle.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["build.rs", "src/m/x.rs", "src/main.rs"]);
    assert_eq!(
        (
            out.bundle.repository_id.as_str(),
            out.bundle.commit.as_str()
        ),
        ("7", COMMIT)
    );
    assert_eq!(*r.lists.borrow(), ["", "src", "src/m"]);
}

#[test]
fn bundle_feeds_the_graph_build_unchanged_and_is_deterministic() {
    let a = run(&happy()).unwrap().bundle;
    assert_eq!(a, run(&happy()).unwrap().bundle);
    let graph = build(&a, "2026-12-08T00:00:00Z").unwrap();
    assert_eq!(graph.commit, COMMIT);
    assert!(graph.gaps.is_empty());
}

#[test]
fn every_unreadable_file_is_listed_and_becomes_a_graph_gap() {
    let r = Repo::default()
        .dir(
            "",
            vec![
                file("big.rs", MAX_FILE_BYTES as u64 + 1),
                file("gone.rs", 1),
                file("bin.rs", 1),
                file("bad.rs", 1),
                file("flaky.rs", 1),
                file("ok.rs", 6),
                odd("link.rs"),
                odd("link.txt"),
            ],
        )
        .file("gone.rs", Ok(ContentOutcome::Missing))
        .file("bin.rs", Ok(ContentOutcome::Unsupported))
        .file("bad.rs", Ok(ContentOutcome::HashMismatch))
        .file("flaky.rs", Err(SourceReadError::Unavailable))
        .file("ok.rs", found("ok.rs", "fn k(){}"));
    let out = run(&r).unwrap();
    assert!(!out.complete);
    assert_eq!(out.bundle.files.len(), 1);
    let skipped: Vec<_> = out
        .bundle
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.why.as_str()))
        .collect();
    assert_eq!(
        skipped,
        [
            ("bad.rs", "hash mismatch"),
            ("big.rs", "over the size bound"),
            ("bin.rs", "symlink, submodule or not UTF-8"),
            ("flaky.rs", "unavailable"),
            ("gone.rs", "missing at this commit"),
            ("link.rs", "symlink, submodule or unreadable name"),
        ]
    );
    assert!(
        !r.reads.borrow().contains(&"big.rs".to_string()),
        "oversized files are never fetched"
    );
    let graph = build(&out.bundle, "2026-12-08T00:00:00Z").unwrap();
    assert_eq!(graph.gaps.len(), 6);
}

#[test]
fn a_file_answered_for_another_repository_commit_or_path_is_not_trusted() {
    let mut wrong = found("other.rs", "fn z(){}");
    if let Ok(ContentOutcome::Found { file }) = &mut wrong {
        file.commit = "c9".into();
    }
    let mut other_repo = found("b.rs", "fn z(){}");
    if let Ok(ContentOutcome::Found { file }) = &mut other_repo {
        file.repository_id = "8".into();
    }
    let r = Repo::default()
        .dir("", vec![file("a.rs", 1), file("b.rs", 1), file("c.rs", 1)])
        .file("a.rs", wrong)
        .file("b.rs", other_repo)
        .file("c.rs", found("other.rs", "fn z(){}"));
    let out = run(&r).unwrap();
    assert!(out.bundle.files.is_empty());
    assert_eq!(out.bundle.skipped.len(), 3);
    assert!(out.bundle.skipped.iter().all(|s| s.why == "wrong revision"));
}

#[test]
fn unlistable_directories_are_skipped_not_lost() {
    let mut r = Repo::default().dir("", vec![dir("a"), dir("b"), dir("c"), file("ok.rs", 1)]);
    r.dirs.insert("a".into(), Err(SourceReadError::Unavailable));
    r.dirs.insert("b".into(), Ok(ListOutcome::Missing));
    r.dirs.insert("c".into(), Ok(ListOutcome::Entries(vec![])));
    r = r.file("ok.rs", found("ok.rs", "fn k(){}"));
    let out = run(&r).unwrap();
    let skipped: Vec<_> = out
        .bundle
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.why.as_str()))
        .collect();
    assert_eq!(
        skipped,
        [
            ("a", "directory unavailable"),
            ("b", "directory missing at this commit")
        ]
    );
    assert!(!out.complete);
}

#[test]
fn a_denial_aborts_the_run_with_no_bundle() {
    let on_list = Repo {
        dirs: [("".to_string(), Err(SourceReadError::Unauthorized))].into(),
        ..Repo::default()
    };
    assert_eq!(run(&on_list), Err(ProduceError::Unauthorized));
    let r = Repo::default()
        .dir("", vec![file("a.rs", 1), file("b.rs", 1)])
        .file("a.rs", Err(SourceReadError::Unauthorized))
        .file("b.rs", found("b.rs", "fn b(){}"));
    assert_eq!(run(&r), Err(ProduceError::Unauthorized));
    assert_eq!(
        *r.reads.borrow(),
        ["a.rs"],
        "no further file is read after a denial"
    );
}

#[test]
fn the_list_call_cap_is_reported_as_unvisited_directories() {
    let top: Vec<DirEntry> = (0..MAX_DIRS + 3)
        .map(|i| dir(&format!("d{i:05}")))
        .collect();
    let mut r = Repo::default().dir("", top);
    for i in 0..MAX_DIRS + 3 {
        r = r.dir(&format!("d{i:05}"), vec![]);
    }
    let out = run(&r).unwrap();
    assert_eq!(r.lists.borrow().len(), MAX_DIRS);
    assert_eq!(
        out.bundle.skipped.len(),
        4,
        "the last four directories were never listed"
    );
    assert!(out
        .bundle
        .skipped
        .iter()
        .all(|s| s.why == "directory not listed: list-call cap"));
    assert!(!out.complete);
}

#[test]
fn more_files_than_the_bundle_allows_is_an_error() {
    let many: Vec<DirEntry> = (0..5_001).map(|i| file(&format!("f{i}.rs"), 1)).collect();
    assert_eq!(
        run(&Repo::default().dir("", many)),
        Err(ProduceError::TooManyFiles)
    );
}

#[test]
fn a_directory_the_port_cannot_address_is_a_skip_not_silence() {
    let r = Repo::default()
        .dir(
            "",
            vec![
                unreadable_dir("my crate"),
                unreadable_dir(".hidden"),
                file("ok.rs", 1),
            ],
        )
        .file("ok.rs", found("ok.rs", "fn k(){}"));
    let out = run(&r).unwrap();
    assert!(!out.complete);
    let skipped: Vec<_> = out
        .bundle
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.why.as_str()))
        .collect();
    assert_eq!(skipped, [("my crate", "directory name cannot be read")]);
}

#[test]
fn the_callers_bounds_are_honoured_and_never_exceed_the_ceiling() {
    let r = happy();
    let out = run_with(
        &r,
        Limits {
            max_list_calls: 2,
            max_files: 10,
        },
    )
    .unwrap();
    assert_eq!(*r.lists.borrow(), ["", "src"]);
    assert_eq!(out.bundle.skipped.len(), 1);
    assert_eq!(out.bundle.skipped[0].path, "src/m");
    assert_eq!(
        out.bundle.skipped[0].why,
        "directory not listed: list-call cap"
    );

    assert_eq!(
        run_with(
            &happy(),
            Limits {
                max_list_calls: 10,
                max_files: 2
            }
        ),
        Err(ProduceError::TooManyFiles)
    );
    let huge = Limits {
        max_list_calls: usize::MAX,
        max_files: usize::MAX,
    };
    assert!(!huge.is_valid());
    assert!(
        run_with(&happy(), huge).unwrap().complete,
        "lowered to the ceiling, not rejected"
    );
}

#[test]
fn limits_are_valid_only_between_one_and_the_ceiling() {
    let c = Limits::CEILING;
    assert!(c.is_valid());
    assert!(!Limits {
        max_list_calls: 0,
        ..c
    }
    .is_valid());
    assert!(!Limits { max_files: 0, ..c }.is_valid());
    assert!(!Limits {
        max_files: c.max_files + 1,
        ..c
    }
    .is_valid());
    assert!(!Limits {
        max_list_calls: c.max_list_calls + 1,
        ..c
    }
    .is_valid());
}
