//! #1719 slice 2: the persisted Layer 2 code graph over the `fixtures/code` source bundle.
use portfolio_app::code_graph::*;
use portfolio_app::impact_graph::{Freshness, LoadError};

const BUNDLE: &str = include_str!("../../../fixtures/code/bundle.json");
const AT: &str = "2026-12-07T00:00:00Z";

fn bundle() -> SourceBundle {
    serde_json::from_str(BUNDLE).unwrap()
}
fn doc() -> CodeGraphDoc {
    build(&bundle(), AT).unwrap()
}
fn who(
    doc: &CodeGraphDoc,
    symbol: &str,
    direction: Direction,
) -> Vec<(String, String, Resolution)> {
    let a = query(doc, symbol, direction, Some("c1")).unwrap();
    a.matches
        .iter()
        .flat_map(|m| &m.related)
        .map(|r| (r.path.clone(), format!("{:?}", r.reference), r.resolution))
        .collect()
}

#[test]
fn a_rebuild_is_identical_and_the_digest_ignores_build_time() {
    let (a, b) = (doc(), doc());
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
    let later = build(&bundle(), "2027-01-01T00:00:00Z").unwrap();
    assert_eq!(
        (later.digest.as_str(), later.built_at.as_str()),
        (a.digest.as_str(), "2027-01-01T00:00:00Z")
    );
    let reread: CodeGraphDoc = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
    assert_eq!(reread, a);
    assert!(a.gaps.is_empty() && a.commit == "c1");
}

#[test]
fn qualified_calls_resolve_through_paths_aliases_and_self() {
    let d = doc();
    // the path-qualified call, the `use ... {self, round}` bare call, and the call inside a method
    let callers = who(&d, "util::round", Direction::Callers);
    let paths: Vec<_> = callers.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(
        paths,
        [
            "mini_core::shapes",
            "mini_core::shapes::Shape::area",
            "mini_core::total_area"
        ]
    );
    assert!(callers.iter().all(|c| c.2 == Resolution::Qualified));
    // `Self::checked(..)` inside `Shape::new`, and a call from another crate through a glob import
    assert_eq!(
        who(&d, "Shape::checked", Direction::Callers),
        [(
            "mini_core::shapes::Shape::new".into(),
            "Call".into(),
            Resolution::Qualified
        )]
    );
    assert_eq!(
        who(&d, "area_of", Direction::Callers),
        [(
            "mini_cli::main".into(),
            "Call".into(),
            Resolution::Qualified
        )]
    );
}

#[test]
fn same_named_functions_in_two_modules_stay_distinct() {
    let d = doc();
    let a = query(&d, "round", Direction::Callers, Some("c1")).unwrap();
    let by: Vec<_> = a
        .matches
        .iter()
        .map(|m| (m.symbol.path.as_str(), m.related.len()))
        .collect();
    assert_eq!(
        by,
        [
            ("mini_core::util::round", 3),
            ("mini_core::util::inner::round", 1)
        ]
    );
    assert_eq!(
        who(&d, "inner::round", Direction::Callers),
        [(
            "mini_cli::main".into(),
            "Call".into(),
            Resolution::Qualified
        )]
    );
}

#[test]
fn text_in_strings_and_comments_and_external_names_make_no_edges() {
    let d = doc();
    // `Shape::new(1.0)` appears only inside a string in `describe`; `Vec::new` and `v.push` are external
    let new = who(&d, "Shape::new", Direction::Callers);
    assert_eq!(new.len(), 1);
    assert!(new[0].0 == "mini_cli::main");
    assert!(d
        .symbols
        .iter()
        .all(|s| s.name != "ghost" && s.name != "push"));
    assert!(who(&d, "describe", Direction::Callees)
        .iter()
        .all(|c| !c.0.contains("Vec")));
}

#[test]
fn callees_answer_the_other_direction() {
    let d = doc();
    let out: Vec<_> = who(&d, "describe", Direction::Callees)
        .into_iter()
        .map(|c| c.0)
        .collect();
    assert_eq!(out, ["mini_core::util::label"]);
}

#[test]
fn bare_trait_method_calls_are_name_based_and_say_so() {
    let d = doc();
    let calls = who(&d, "Area::area", Direction::Callers);
    assert!(calls
        .iter()
        .all(|c| c.1 == "Method" && c.2 != Resolution::Qualified));
    assert!(calls
        .iter()
        .any(|c| c.0 == "mini_core::total_area" && c.2 == Resolution::Name));
}

#[test]
fn freshness_is_fresh_stale_or_unchecked_and_never_assumed() {
    let d = doc();
    let q = |cur| query(&d, "label", Direction::Callers, cur).unwrap();
    let (fresh, stale, unchecked) = (q(Some("c1")), q(Some("c2")), q(None));
    assert_eq!(
        (fresh.freshness, fresh.complete, fresh.current.clone()),
        (Freshness::Fresh, true, None)
    );
    assert_eq!(
        (stale.freshness, stale.complete, stale.current.as_deref()),
        (Freshness::Stale, false, Some("c2"))
    );
    assert_eq!(
        (unchecked.freshness, unchecked.complete),
        (Freshness::Unchecked, false)
    );
    assert_eq!(fresh.commit, "c1");
}

#[test]
fn an_unreadable_file_is_a_gap_and_the_answer_is_not_complete() {
    let mut b = bundle();
    b.files.push(SourceFile {
        path: "crates/mini-core/src/broken.rs".into(),
        text: "fn open() { let s = \"never closed;\n}".into(),
    });
    let d = build(&b, AT).unwrap();
    assert_eq!(d.gaps.len(), 1);
    assert_eq!(d.gaps[0].path, "crates/mini-core/src/broken.rs");
    assert_eq!(d.gaps[0].what, "unterminated string");
    let a = query(&d, "label", Direction::Callers, Some("c1")).unwrap();
    assert!(!a.complete && a.freshness == Freshness::Fresh);
    let mut big = bundle();
    big.files[0].text = "//".repeat(MAX_FILE_BYTES);
    assert!(build(&big, AT).unwrap().gaps[0].what.contains("size bound"));
}

#[test]
fn an_unknown_symbol_is_an_error_not_an_empty_answer() {
    assert_eq!(
        query(&doc(), "nope", Direction::Callers, Some("c1")).unwrap_err(),
        QueryError::UnknownSymbol("nope".into())
    );
}

#[test]
fn bad_bundles_and_edited_graphs_are_refused() {
    let mut b = bundle();
    b.contract = "portfolio-source-bundle-v2".into();
    assert!(matches!(build(&b, AT), Err(LoadError::Contract(_))));
    let mut dup = bundle();
    dup.files.push(dup.files[0].clone());
    assert!(matches!(build(&dup, AT), Err(LoadError::DuplicateFile(_))));
    for bad in ["/etc/passwd.rs", "../x.rs", "a/../../x.rs", ""] {
        let mut u = bundle();
        u.files[0].path = bad.into();
        assert!(
            matches!(build(&u, AT), Err(LoadError::UnsafePath(_))),
            "{bad}"
        );
    }
    let mut many = bundle();
    many.files = (0..=MAX_FILES)
        .map(|i| SourceFile {
            path: format!("src/f{i}.rs"),
            text: String::new(),
        })
        .collect();
    assert!(matches!(build(&many, AT), Err(LoadError::TooManyFiles(_))));

    let mut edited = doc();
    edited.edges.pop();
    assert_eq!(
        query(&edited, "label", Direction::Callers, Some("c1")).unwrap_err(),
        QueryError::Load(LoadError::Digest)
    );
    let mut dangling = doc();
    dangling.edges[0].to = 99_999;
    dangling.digest = dangling.compute_digest();
    assert_eq!(dangling.verify(), Err(LoadError::Corrupt));
    let mut unknown = serde_json::to_value(doc()).unwrap();
    unknown["extra"] = true.into();
    assert!(serde_json::from_value::<CodeGraphDoc>(unknown).is_err());
}

#[test]
fn files_the_producer_skipped_are_gaps_so_the_answer_is_not_complete() {
    let mut b = bundle();
    b.skipped.push(SkippedFile {
        path: "crates/mini-core/src/huge.rs".into(),
        why: "over the size bound".into(),
    });
    let d = build(&b, AT).unwrap();
    assert_eq!(d.gaps.len(), 1);
    assert_eq!(d.gaps[0].what, "not scanned: over the size bound");
    assert!(
        !query(&d, "label", Direction::Callers, Some("c1"))
            .unwrap()
            .complete
    );
}

#[test]
fn an_alias_used_for_two_targets_is_not_resolved_through_either() {
    let mut b = bundle();
    b.files = vec![SourceFile {
        path: "crates/c/src/lib.rs".into(),
        text: "pub mod left { pub fn go() {} }\npub mod right { pub fn go() {} }\n\
                   mod a { use crate::left::go as run; pub fn f() { run(); } }\n\
                   mod b { use crate::right::go as run; pub fn g() { run(); } }\n"
            .into(),
    }];
    let d = build(&b, AT).unwrap();
    // The `use` lines themselves stay exact; the calls through the ambiguous alias make no qualified edge.
    for target in ["left::go", "right::go"] {
        let got = who(&d, target, Direction::Callers);
        assert!(
            got.iter()
                .all(|(_, k, r)| k == "Use" || *r != Resolution::Qualified),
            "{target}: {got:?}"
        );
    }
}

#[test]
fn a_receiver_call_is_not_rewritten_by_an_import_of_the_same_name() {
    let mut b = bundle();
    b.files = vec![SourceFile {
        path: "crates/c/src/lib.rs".into(),
        text: "use std::fs::read;\npub struct S;\nimpl S { pub fn read(&self) {} }\npub fn caller(s: S) { s.read(); }\n".into(),
    }];
    let d = build(&b, AT).unwrap();
    let got = who(&d, "S::read", Direction::Callers);
    assert!(got.iter().any(|(p, _, _)| p == "c::caller"), "{got:?}");
}

#[test]
fn unsupported_syntax_is_a_gap_so_fresh_is_never_exhaustive() {
    let mut b = bundle();
    b.files.push(SourceFile {
        path: "crates/mini-core/src/hard.rs".into(),
        text: "pub fn a() { take::<{ label() }>(); }\n".into(),
    });
    let d = build(&b, AT).unwrap();
    assert_eq!(d.gaps.len(), 1);
    assert_eq!(d.gaps[0].path, "crates/mini-core/src/hard.rs");
    assert!(d.gaps[0].what.starts_with("unsupported generic arguments"));
    let a = query(&d, "label", Direction::Callers, Some("c1")).unwrap();
    assert!(a.freshness == Freshness::Fresh && !a.complete);
    // The unmodified fixture stays complete, so the distinction is real.
    assert!(
        query(&doc(), "label", Direction::Callers, Some("c1"))
            .unwrap()
            .complete
    );
}
