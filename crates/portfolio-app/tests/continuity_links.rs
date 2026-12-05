use portfolio_app::activity_derive::{Flag, Label, LinkCandidate};
use portfolio_app::continuity::{from_links, BoardLink, BoardRelation, RegistryRelation};
use portfolio_app::knowledge_candidates::KnownEntity;
use portfolio_domain::continuity::{
    resume, Basis, Family, Field, ResumeInput, SourceStatus, Standing,
};
use std::path::Path;

fn known(ids: &[&str]) -> Vec<KnownEntity> {
    ids.iter()
        .map(|i| KnownEntity {
            id: (*i).into(),
            name: (*i).into(),
        })
        .collect()
}

fn cand(repo_id: u64, project: &str, flags: Vec<Flag>) -> LinkCandidate {
    LinkCandidate {
        id: format!("c{repo_id}{project}"),
        repo_id,
        project_id: project.into(),
        label: Label::UnverifiedNameMatch,
        flags,
        evidence: vec![],
    }
}

fn rel(claim: &str, object: &str) -> RegistryRelation {
    RegistryRelation {
        claim_id: claim.into(),
        subject: "proj-atlas".into(),
        predicate: "depends_on".into(),
        object: object.into(),
        object_label: format!("{object} label"),
    }
}

fn board(other: u64, title: Option<&str>) -> BoardLink {
    BoardLink {
        card: 1037,
        relation: BoardRelation::DependsOn,
        other,
        other_title: title.map(Into::into),
    }
}

fn fixture_input() -> ResumeInput {
    let obs = from_links(
        "proj-atlas",
        &known(&[
            "proj-atlas",
            "proj-core",
            "proj-other",
            "repo-gh-7",
            "repo-gh-9",
        ]),
        &[
            cand(7, "proj-atlas", vec![Flag::SharedRepository]),
            cand(7, "proj-other", vec![Flag::SharedRepository]),
            cand(
                9,
                "proj-atlas",
                vec![Flag::Fork, Flag::MultipleRepositories],
            ),
        ],
        &[rel("claim-9", "proj-core"), rel("claim-10", "proj-secret")],
        &[board(1036, Some("Knowledge candidates")), board(1035, None)],
    );
    ResumeInput {
        project_id: "proj-atlas".into(),
        name: "Atlas".into(),
        as_of: "2026-11-30T00:00:00Z".into(),
        stale_after_days: 90,
        dormant_after_days: 60,
        sources: [
            Family::Registry,
            Family::Activity,
            Family::Knowledge,
            Family::Memory,
            Family::Board,
        ]
        .into_iter()
        .map(|f| (f, SourceStatus::Available))
        .collect(),
        last_push: None,
        observations: obs,
    }
}

#[test]
fn kinds_basis_and_standing() {
    let o = fixture_input().observations;
    assert_eq!(
        o.len(),
        5,
        "hidden target and other project's candidate omitted"
    );
    assert!(o.iter().all(|x| x.field == Field::Dependencies));
    let names: Vec<_> = o
        .iter()
        .filter(|x| x.source.family == Family::Activity)
        .collect();
    assert_eq!(names.len(), 2);
    for n in names {
        assert_eq!(n.basis, Basis::Inferred);
        assert_eq!(n.standing, Standing::Uncertain);
        assert!(n.text.contains("unverified name match"));
    }
    assert!(o
        .iter()
        .filter(|x| x.source.family != Family::Activity)
        .all(|x| x.basis == Basis::Observed && x.standing == Standing::Current));
    assert!(o
        .iter()
        .any(|x| x.text.contains("fork; multiple_repositories")));
}

#[test]
fn invisible_project_yields_nothing() {
    let o = from_links(
        "proj-atlas",
        &known(&["proj-core"]),
        &[cand(7, "proj-atlas", vec![])],
        &[rel("c", "proj-core")],
        &[board(1, None)],
    );
    assert!(o.is_empty());
}

#[test]
fn board_link_without_title_invents_none() {
    let o = from_links(
        "proj-atlas",
        &known(&["proj-atlas"]),
        &[],
        &[],
        &[board(1035, None)],
    );
    assert_eq!(o[0].text, "card #1037 depends on card #1035");
    assert_eq!(o[0].source.locator, "board:card:1037");
}

#[test]
fn registry_locator_is_escaped() {
    let o = from_links(
        "proj-atlas",
        &known(&["proj-atlas", "proj-core"]),
        &[],
        &[rel("a/b:c@d", "proj-core")],
        &[],
    );
    assert_eq!(o[0].source.locator, "a%2Fb%3Ac%40d");
}

#[test]
fn golden_context() {
    let input = fixture_input();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/continuity");
    let got_in = serde_json::to_value(&input).unwrap();
    let got_out = serde_json::to_value(resume(&input).unwrap()).unwrap();
    if std::env::var_os("UPDATE_LINKS_FIXTURES").is_some() {
        let w = |n: &str, v: &serde_json::Value| {
            std::fs::write(dir.join(n), serde_json::to_string_pretty(v).unwrap() + "\n").unwrap()
        };
        w("links.input.json", &got_in);
        w("links.golden.json", &got_out);
    }
    let read = |n: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(dir.join(n)).unwrap()).unwrap()
    };
    assert_eq!(read("links.input.json"), got_in);
    assert_eq!(read("links.golden.json"), got_out);
}

#[test]
fn hidden_repositories_and_projects_change_nothing() {
    let visible = known(&["proj-atlas", "proj-other", "repo-gh-7", "repo-gh-9"]);
    let shown = [
        cand(7, "proj-atlas", vec![Flag::Fork]),
        cand(7, "proj-other", vec![Flag::Fork]),
        cand(9, "proj-atlas", vec![]),
    ];
    // The unfiltered source also holds a hidden repository (8) and a hidden project: the shared and
    // multiple-repository flags the full source would carry must not leak, nor may the names.
    let mut all = shown.to_vec();
    all.push(cand(8, "proj-atlas", vec![]));
    all.push(cand(7, "proj-hidden", vec![]));
    all[0]
        .flags
        .extend([Flag::SharedRepository, Flag::MultipleRepositories]);
    let run = |c: &[LinkCandidate]| from_links("proj-atlas", &visible, c, &[], &[]);
    let (with, without) = (run(&all), run(&shown));
    assert_eq!(with, without);
    assert!(with.iter().all(|o| !o.text.contains("repository 8")));
    assert!(with.iter().any(|o| o
        .text
        .contains("fork; shared_repository; multiple_repositories")));
}
