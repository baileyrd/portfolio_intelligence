use portfolio_domain::content::*;
use portfolio_domain::overlap::*;
use portfolio_domain::Status;

fn cands(repo: &str, text: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repo.into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b".into(),
        text: text.into(),
    })
    .0
}
fn run(all: &[Candidate]) -> Overlaps {
    compare(all, &[], &|_| false, 10)
}
fn pair(a: &str, b: &str) -> Vec<Candidate> {
    let mut v = cands("repo-a", &format!("## Capabilities\n{a}\n"));
    v.extend(cands("repo-b", &format!("## Capabilities\n{b}\n")));
    v
}
#[test]
fn differently_named_supported_overlap_cites_both_sides() {
    let o = run(&pair(
        "- `http-gateway`: Routes incoming HTTP requests to backend services",
        "- `edge-router`: Routes incoming HTTP requests to backend services quickly",
    ));
    assert_eq!(o.items.len(), 1);
    let i = &o.items[0];
    assert_eq!(i.kind, Kind::SupportedOverlap);
    assert_eq!(
        (i.a.repository_id.as_str(), i.b.repository_id.as_str()),
        ("repo-a", "repo-b")
    );
    assert!(i.a.evidence.line == 2 && i.b.evidence.sha256.len() == 64);
    assert!(i.missing_comparisons[0].contains("Behavior not compared"));
    assert!(!i.next_action.is_empty() && i.analyzer == "overlap/3");
}
#[test]
fn same_name_alone_is_never_support() {
    let o = run(&pair("- `gateway`", "- `gateway`"));
    assert_eq!(o.items[0].kind, Kind::UnverifiedNameMatch);
    let o = run(&pair(
        "- `gateway`: Routes HTTP requests to services",
        "- `gateway`: Streams recorded audio files",
    ));
    assert_eq!(o.items[0].kind, Kind::SameNameDifferentFunction);
}
#[test]
fn multi_word_names_without_descriptions_are_never_support() {
    let o = run(&pair("- `http-gateway`", "- `http-gateway`"));
    assert_eq!(
        (o.items[0].kind, o.items[0].similarity_pct),
        (Kind::UnverifiedNameMatch, 0)
    );
    let o = run(&pair(
        "- `http-gateway`",
        "- `http-gateway`: Routes incoming HTTP requests to services",
    ));
    assert_eq!(o.items[0].kind, Kind::UnverifiedNameMatch);
    assert!(run(&pair("- `auth-token-cache`", "- `token-cache-auth`"))
        .items
        .is_empty());
}
#[test]
fn unrelated_names_and_text_yield_nothing_and_same_repo_is_skipped() {
    assert!(run(&pair(
        "- `cache`: Stores recent results",
        "- `auth`: Signs users in"
    ))
    .items
    .is_empty());
    let mut v = cands("repo-a", "## Capabilities\n- `x`: Routes HTTP requests to services\n- `y`: Routes HTTP requests to services\n");
    assert!(run(&v).items.is_empty());
    v.extend(cands(
        "repo-b",
        "## Capabilities\n- `z`: Routes HTTP requests to services\n",
    ));
    assert_eq!(run(&v).items.len(), 2);
}
#[test]
fn planned_side_is_labelled_and_never_supported() {
    let mut v = cands(
        "repo-a",
        "## Capabilities\n- `gw`: Routes incoming HTTP requests to services\n",
    );
    v.extend(cands(
        "repo-b",
        "## Planned capabilities\n- `rt`: Routes incoming HTTP requests to services\n",
    ));
    let o = run(&v);
    assert_eq!(o.items[0].kind, Kind::PlannedOverlap);
    assert!(o.items[0].b.flags.contains(&Flag::Planned) && o.items[0].b.status == Status::Planned);
}
#[test]
fn stale_and_conflicting_inputs_stay_labelled() {
    let mut v = pair(
        "- `gw`: Routes incoming HTTP requests to services\n- `gw`: Totally different description here",
        "- `rt`: Routes incoming HTTP requests to services",
    );
    v.retain(|c| c.label != "Totally different description here" || c.repository_id == "repo-a");
    let o = compare(&v, &[], &|c| c.repository_id == "repo-b", 10);
    let i = o
        .items
        .iter()
        .find(|i| i.kind == Kind::SupportedOverlap)
        .unwrap();
    assert!(i.b.flags.contains(&Flag::Stale));
    assert!(i.a.flags.contains(&Flag::Conflicting));
    assert!(i.missing_comparisons.iter().any(|m| m.contains("stale")));
    assert!(i
        .missing_comparisons
        .iter()
        .any(|m| m.contains("conflicting")));
}
#[test]
fn output_is_bounded_and_independent_of_input_order() {
    let mut v = pair(
        "- `a1`: Routes incoming HTTP requests to services\n- `a2`: Stores recent query results in memory",
        "- `b1`: Routes incoming HTTP requests to services\n- `b2`: Stores recent query results in memory",
    );
    let full = run(&v);
    assert_eq!(full.items.len(), 2);
    v.reverse();
    assert_eq!(run(&v), full);
    let one = compare(&v, &[], &|_| false, 1);
    assert!(one.truncated && one.items.len() == 1 && !full.truncated);
    assert_eq!(one.items[0], full.items[0]);
}
#[test]
fn conflicting_descriptions_keep_one_order_for_every_input_order() {
    // repo-a describes `gw` two ways; both agree fully with repo-b, so the two items tie on kind,
    // similarity, contracts and repositories and differ only in their sides.
    let v = pair(
        "- `gw`: Routes incoming HTTP requests to services\n- `gw`: Services routes incoming HTTP requests",
        "- `rt`: Routes incoming HTTP requests to services",
    );
    let want = run(&v);
    assert_eq!(want.items.len(), 2);
    assert!(want.items[0].a.flags.contains(&Flag::Conflicting));
    for start in 0..v.len() {
        let mut turned = v.clone();
        turned.rotate_left(start);
        assert_eq!(run(&turned), want, "rotated by {start}");
        turned.reverse();
        assert_eq!(run(&turned), want, "rotated by {start}, reversed");
    }
}

fn kinds(a: &str, b: &str) -> Vec<Kind> {
    run(&pair(a, b)).items.iter().map(|i| i.kind).collect()
}
#[test]
fn threshold_needs_two_shared_words() {
    // One shared word at 100% of the union is still not enough.
    assert!(kinds("- `a1`: Routes traffic", "- `b1`: Traffic").is_empty());
    assert_eq!(
        kinds("- `a1`: Routes traffic", "- `b1`: Routes traffic"),
        [Kind::SupportedOverlap]
    );
}
#[test]
fn threshold_needs_half_the_union() {
    // 2 shared of 4 = 50% matches; 2 shared of 5 = 40% does not.
    assert_eq!(
        kinds("- `a1`: alpha beta gamma", "- `b1`: alpha beta delta"),
        [Kind::SupportedOverlap]
    );
    assert!(kinds(
        "- `a1`: alpha beta gamma delta",
        "- `b1`: alpha beta epsilon zeta"
    )
    .is_empty());
    // Just under half: 12 shared of 25 = 48% does not match; 12 of 24 = 50% does. Labels stay
    // under the 120-character label cap, which would otherwise cut words from the union.
    let words = |p: &str, n: usize| -> String {
        (0..n)
            .map(|i| format!("{p}{i:02}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let a = format!("- `a1`: {} {}", words("w", 12), words("x", 7));
    let b = format!("- `b1`: {} {}", words("w", 12), words("y", 6));
    assert!(kinds(&a, &b).is_empty());
    let a = format!("- `a1`: {} {}", words("w", 12), words("x", 6));
    assert_eq!(kinds(&a, &b), [Kind::SupportedOverlap]);
}
#[test]
fn ids_that_normalize_to_nothing_never_name_match() {
    assert!(kinds("- `-`: One thing", "- `_`: Another thing").is_empty());
    assert!(kinds("- `.`", "- `-`").is_empty());
}
#[test]
fn early_trimming_keeps_the_same_prefix_as_a_full_run() {
    // 4 repositories x 12 bullets, names and words drawn so many pairs match in every kind.
    let words = ["routes", "http", "requests", "audio", "stream", "cache"];
    let all: Vec<Candidate> = (0..4)
        .flat_map(|r| {
            let body: String = (0..12)
                .map(|k| {
                    let w = |n: usize| words[(r * 5 + k * 7 + n) % words.len()];
                    match k % 3 {
                        0 => format!("- `gw{}`\n", k % 4),
                        _ => format!("- `gw{}`: {} {} {}\n", k % 4, w(0), w(1), w(k)),
                    }
                })
                .collect();
            cands(&format!("repo{r}"), &format!("## Capabilities\n{body}"))
        })
        .collect();
    let full = compare(&all, &[], &|_| false, usize::MAX);
    assert!(full.items.len() > 50 && !full.truncated);
    for max in [0, 1, 3, 10, 25] {
        let o = compare(&all, &[], &|_| false, max);
        assert_eq!(o.items, full.items[..max], "max {max}");
        assert!(o.truncated);
    }
}

fn facts(repo: &str, commit: &str, pk: &[&str], dep: &[&str], paths: &[&str]) -> RepoFacts {
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    RepoFacts {
        repository_id: repo.into(),
        commit: commit.into(),
        packages: set(pk),
        dependencies: set(dep),
        paths: set(paths),
    }
}
const A: &str = "- `http-gateway`: Routes incoming HTTP requests to backend services";
const B: &str = "- `edge-router`: Routes incoming HTTP requests to backend services quickly";

#[test]
fn shared_dependencies_and_paths_annotate_but_never_change_the_kind() {
    let f = [
        facts("repo-a", "c1", &[], &["tokio", "serde"], &["src/router"]),
        facts(
            "repo-b",
            "c1",
            &[],
            &["tokio", "hyper"],
            &["src/router", "src/x"],
        ),
    ];
    let o = compare(&pair(A, B), &f, &|_| false, 10);
    let i = &o.items[0];
    assert_eq!(i.kind, Kind::SupportedOverlap);
    assert_eq!(i.support.shared_dependencies, ["tokio"]);
    assert_eq!(i.support.shared_paths, ["src/router"]);
    assert!(i.support.link.is_none());
    assert!(!i
        .missing_comparisons
        .iter()
        .any(|m| m.contains("not available")));
}
#[test]
fn shared_dependencies_alone_never_create_a_candidate() {
    let f = [
        facts("repo-a", "c1", &[], &["tokio"], &["src"]),
        facts("repo-b", "c1", &[], &["tokio"], &["src"]),
    ];
    let o = compare(
        &pair(
            "- `gateway`: Routes HTTP requests to services",
            "- `recorder`: Streams recorded audio files",
        ),
        &f,
        &|_| false,
        10,
    );
    assert!(o.items.is_empty());
}
#[test]
fn declared_dependency_with_related_wording_is_complementary() {
    let f = [
        facts("repo-a", "c1", &[], &["edge-core"], &[]),
        facts("repo-b", "c1", &["edge-core"], &[], &[]),
    ];
    let o = compare(
        &pair(
            "- `gateway`: Routes incoming HTTP requests to services",
            "- `core`: Parses HTTP request headers",
        ),
        &f,
        &|_| false,
        10,
    );
    assert_eq!(o.items.len(), 1);
    let i = &o.items[0];
    assert_eq!(i.kind, Kind::Complementary);
    let l = i.support.link.as_ref().unwrap();
    assert_eq!(
        (l.consumer.as_str(), l.provider.as_str(), l.package.as_str()),
        ("repo-a", "repo-b", "edge-core")
    );
    assert!(i.next_action.contains("separate"));
    // Same pair without the declared link stays unreported.
    assert!(compare(
        &pair(
            "- `gateway`: Routes incoming HTTP requests to services",
            "- `core`: Parses HTTP request headers",
        ),
        &[],
        &|_| false,
        10
    )
    .items
    .is_empty());
}
#[test]
fn missing_and_wrong_revision_facts_are_missing_comparisons() {
    let f = [facts("repo-a", "OTHER", &[], &[], &[])];
    let i = &compare(&pair(A, B), &f, &|_| false, 10).items[0];
    let m = i.missing_comparisons.join("|");
    assert!(m.contains("not pinned to the revision") && m.contains("not available for repo-b"));
}
#[test]
fn facts_do_not_depend_on_input_order() {
    let f = [
        facts("repo-a", "c1", &["p"], &["q"], &[]),
        facts("repo-b", "c1", &["q"], &["p"], &[]),
    ];
    let mut r = f.to_vec();
    r.reverse();
    let c = pair(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
    );
    assert_eq!(
        compare(&c, &f, &|_| false, 10),
        compare(&c, &r, &|_| false, 10)
    );
}

#[test]
fn blank_package_names_never_create_a_link() {
    let f = [
        facts("repo-a", "c1", &[], &["", " "], &[""]),
        facts("repo-b", "c1", &["", " "], &["", " "], &[""]),
    ];
    let c = pair(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
    );
    assert!(compare(&c, &f, &|_| false, 10).items.is_empty());
    let o = compare(&pair(A, B), &f, &|_| false, 10);
    assert!(
        o.items[0].support.shared_dependencies.is_empty()
            && o.items[0].support.shared_paths.is_empty()
    );
}
#[test]
fn repeated_repository_facts_merge_independently_of_order() {
    let split = [
        facts("repo-a", "c1", &[], &[], &[]),
        facts("repo-a", "c1", &[], &["edge-core"], &[]),
        facts("repo-b", "c1", &["edge-core"], &[], &[]),
    ];
    let c = pair(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
    );
    let mut rev = split.to_vec();
    rev.reverse();
    let (x, y) = (
        compare(&c, &split, &|_| false, 10),
        compare(&c, &rev, &|_| false, 10),
    );
    assert_eq!(x, y);
    assert_eq!(x.items[0].kind, Kind::Complementary);
}

#[test]
fn a_link_cannot_borrow_evidence_across_revisions() {
    // Capability evidence is at c1. Consumer facts at c1 lack the dependency; only c2 declares it.
    let split = [
        facts("repo-a", "c1", &[], &[], &[]),
        facts("repo-a", "c2", &[], &["edge-core"], &[]),
        facts("repo-b", "c1", &["edge-core"], &[], &[]),
    ];
    let mut rev = split.to_vec();
    rev.reverse();
    let c = pair(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
    );
    for input in [&split[..], &rev[..]] {
        assert!(compare(&c, input, &|_| false, 10).items.is_empty());
    }
    // Same revision still unions, in either order.
    let same = [
        facts("repo-a", "c1", &[], &[], &[]),
        facts("repo-a", "c1", &[], &["edge-core"], &[]),
        facts("repo-b", "c1", &["edge-core"], &[], &[]),
    ];
    let mut rev = same.to_vec();
    rev.reverse();
    let (x, y) = (
        compare(&c, &same, &|_| false, 10),
        compare(&c, &rev, &|_| false, 10),
    );
    assert_eq!(x, y);
    assert_eq!(x.items[0].kind, Kind::Complementary);
}
#[test]
fn mixed_revision_facts_are_reported_as_a_missing_comparison() {
    let only_c2 = [
        facts("repo-a", "c2", &[], &["tokio"], &[]),
        facts("repo-b", "c1", &[], &["tokio"], &[]),
    ];
    let i = &compare(&pair(A, B), &only_c2, &|_| false, 10).items[0];
    assert!(i.support.shared_dependencies.is_empty());
    assert!(i
        .missing_comparisons
        .iter()
        .any(|m| m.contains("repo-a") && m.contains("not pinned to the revision")));
}
