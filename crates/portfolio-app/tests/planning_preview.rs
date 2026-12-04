use portfolio_app::planning_preview::*;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::*;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, Candidate, ContentFile, Gap};
use portfolio_domain::registry::*;
use sha2::{Digest, Sha256};

const T1: &str = "2026-11-10T10:00:00Z";
const T2: &str = "2026-11-11T10:00:00Z";
const NOW: &str = "2026-11-12T10:00:00Z";
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";

/// Grant that hides sources by record id fragment (a revoked repository or file).
struct Grant(Vec<&'static str>);
impl RegistryAccess for Grant {
    fn can_read(&self, s: &SourceRef) -> bool {
        !self
            .0
            .iter()
            .any(|h| s.record_id == *h || s.record_id.starts_with(h))
    }
}
fn open() -> Grant {
    Grant(vec![])
}
fn record(id: u64, name: &str, at: &str) -> SyncRecord {
    let raw = format!(
        r#"{{"id":{id},"name":"{name}","owner":{{"login":"o"}},"private":true,"archived":false,"fork":false}}"#
    );
    SyncRecord {
        id,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<serde_json::Value>(&raw).unwrap())
                    .unwrap()
            )
        ),
        raw_json: raw,
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: at.into(),
    }
}
fn cands(id: u64, path: &str, text: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repository_entity_id(id),
        path: path.into(),
        commit: "c1".into(),
        blob_id: format!("blob-{id}"),
        text: text.into(),
    })
    .0
}
fn registry(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str) -> RegistryModel {
    build(repos, gaps, retrieved, true)
}
fn build(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str, complete: bool) -> RegistryModel {
    let records: Vec<_> = repos
        .iter()
        .map(|&i| record(i, &format!("r{i}"), T1))
        .collect();
    let candidates: Vec<_> = repos
        .iter()
        .flat_map(|&i| cands(i, &format!("docs/r{i}.md"), DOC))
        .collect();
    let env = map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: complete,
            candidates: &candidates,
            gaps,
            retrieved_at: retrieved,
            recorded_at: T2,
        },
    )
    .unwrap()
    .envelope;
    RegistryModel::record_authorized(env, &open(), &NoAuthority).unwrap()
}
use std::cell::Cell;
struct Board {
    cards: Result<Vec<BoardCard>, String>,
    reads: Cell<u32>,
}
impl BoardRead for Board {
    fn cards(&self, _: &str) -> Result<Vec<BoardCard>, BoardUnavailable> {
        self.reads.set(self.reads.get() + 1);
        self.cards.clone().map_err(BoardUnavailable)
    }
}
fn board(cards: Vec<BoardCard>) -> Board {
    Board {
        cards: Ok(cards),
        reads: Cell::new(0),
    }
}
fn card(n: u64, title: &str, project: &str) -> BoardCard {
    BoardCard {
        number: n,
        title: title.into(),
        project: project.into(),
        column: "ready".into(),
    }
}
fn current(m: &RegistryModel, a: &Grant, project: &str) -> (String, String) {
    let r = portfolio_app::agent_query::query(
        m,
        &portfolio_app::agent_query::WireRequest {
            contract: portfolio_app::agent_query::CONTRACT.into(),
            knowledge: NOW.into(),
            effective: NOW.into(),
            stale_before: T1.into(),
            limit: 100,
            cursor: None,
            query: portfolio_app::agent_query::Query::RecommendNextAction {
                project: project.into(),
            },
        },
        a,
        &NoAuthority,
    )
    .unwrap();
    let key = r
        .items
        .iter()
        .find(|i| {
            i["key"]
                .as_str()
                .unwrap()
                .starts_with("fill_gap:undeclared:maturity")
        })
        .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();
    (key, r.snapshot)
}
fn sel(key: &str, snapshot: &str, project: &str) -> Choice {
    Choice {
        project: project.into(),
        key: key.into(),
        snapshot: snapshot.into(),
        board_project: "portfolio_intelligence".into(),
        knowledge: NOW.into(),
        effective: NOW.into(),
        stale_before: T1.into(),
    }
}
fn run(m: &RegistryModel, a: &Grant, s: &Choice, b: &Board) -> serde_json::Value {
    serde_json::to_value(preview(m, s, b, a, &NoAuthority).unwrap()).unwrap()
}

#[test]
fn proposes_a_card_with_evidence_and_a_prompt_and_only_reads_the_board() {
    let m = registry(&[1], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let b = board(vec![card(1, "Unrelated work", "portfolio_intelligence")]);
    let v = run(&m, &open(), &sel(&key, &snap, &p), &b);
    assert_eq!(
        (v["outcome"].as_str(), v["board"].as_str()),
        (Some("proposed"), Some("checked"))
    );
    assert_eq!(v["actions_taken"].as_array().unwrap().len(), 0);
    assert_eq!(b.reads.get(), 1, "one read, no other port method exists");
    let prop = &v["proposal"];
    assert!(prop["title"]
        .as_str()
        .unwrap()
        .starts_with("Establish evidence for"));
    assert!(prop["codex_prompt"].as_str().unwrap().contains(&key));
    assert_eq!(prop["registry_basis"]["snapshot"], snap.as_str());
    assert!(!prop["acceptance"].as_str().unwrap().is_empty());
}

#[test]
fn an_existing_matching_card_is_reported_instead_of_a_proposal() {
    let m = registry(&[1], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let first = run(&m, &open(), &sel(&key, &snap, &p), &board(vec![]));
    let title = first["proposal"]["title"].as_str().unwrap().to_string();
    // A card keeps its identity suffix even when a human retitles the descriptive part.
    let suffix = &title[title.rfind('[').unwrap()..];
    let retitled = format!("Chase the maturity gap {suffix}");
    for (n, t) in [(7, title.clone()), (8, retitled)] {
        let v = run(
            &m,
            &open(),
            &sel(&key, &snap, &p),
            &board(vec![card(n, &t, "portfolio_intelligence")]),
        );
        assert_eq!(v["outcome"], "existing", "{t}");
        assert_eq!(v["cards"][0]["number"], n);
    }
    // Identity is exact: a different case is a different card.
    let v = run(
        &m,
        &open(),
        &sel(&key, &snap, &p),
        &board(vec![card(
            9,
            &title.to_uppercase(),
            "portfolio_intelligence",
        )]),
    );
    assert_eq!(v["outcome"], "proposed");
}

#[test]
fn a_card_for_another_row_of_the_same_kind_is_not_this_rows_card() {
    let m = registry(&[1], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let first = run(&m, &open(), &sel(&key, &snap, &p), &board(vec![]));
    let title = first["proposal"]["title"].as_str().unwrap().to_string();
    assert!(
        title.contains(&format!("[{key}]")),
        "the row key is in the title"
    );
    assert!(
        title.ends_with(&format!("({p})")),
        "the project id is in the title"
    );
    let other = title.replace(&key, "fill_gap:undeclared:other");
    let v = run(
        &m,
        &open(),
        &sel(&key, &snap, &p),
        &board(vec![card(8, &other, "portfolio_intelligence")]),
    );
    assert_eq!(v["outcome"], "proposed");
}

#[test]
fn a_title_equal_up_to_the_project_id_is_another_projects_card() {
    let m = registry(&[1, 10], &[], T1);
    let (p1, p10) = (repository_entity_id(1), repository_entity_id(10));
    let (key, snap) = current(&m, &open(), &p1);
    let first = run(&m, &open(), &sel(&key, &snap, &p1), &board(vec![]));
    let title = first["proposal"]["title"].as_str().unwrap().to_string();
    // The same title for another project (or a label that normalises alike) is not this card.
    let other = title.replace(&format!("({p1})"), &format!("({p10})"));
    assert_ne!(other, title);
    let v = run(
        &m,
        &open(),
        &sel(&key, &snap, &p1),
        &board(vec![card(11, &other, "portfolio_intelligence")]),
    );
    assert_eq!(v["outcome"], "proposed");
}

#[test]
fn identity_is_the_exact_suffix_not_words_in_the_title() {
    let m = registry(&[1, 10], &[], T1);
    let (p1, p10) = (repository_entity_id(1), repository_entity_id(10));
    let (key, snap) = current(&m, &open(), &p1);
    let proposes = |text: String| {
        let b = board(vec![card(9, &text, "portfolio_intelligence")]);
        run(&m, &open(), &sel(&key, &snap, &p1), &b)["outcome"].clone()
    };
    // The same row for repo-gh-10, or this project's id only inside the label, is not this card.
    assert_eq!(proposes(format!("{key} {p10}")), "proposed");
    assert_eq!(proposes(format!("Do {p1} [{key}] ({p10})")), "proposed");
    // Punctuation differences that normalise to the same words are different rows.
    let other_row = key.replacen(':', "_", 1);
    assert_ne!(other_row, key);
    assert_eq!(proposes(format!("Do it [{other_row}] ({p1})")), "proposed");
    // Words after the identity are not part of it.
    assert_eq!(proposes(format!("Do it [{key}] ({p1}) extra")), "proposed");
    // The exact suffix does match, with trailing whitespace tolerated.
    assert_eq!(proposes(format!("Do it [{key}] ({p1})  ")), "existing");
}

#[test]
fn cards_of_another_board_project_never_count() {
    let m = registry(&[1], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let first = run(&m, &open(), &sel(&key, &snap, &p), &board(vec![]));
    let title = first["proposal"]["title"].as_str().unwrap().to_string();
    let v = run(
        &m,
        &open(),
        &sel(&key, &snap, &p),
        &board(vec![card(7, &title, "some_other_project")]),
    );
    assert_eq!(v["outcome"], "proposed");
    assert!(v["proposal"]["related_cards"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn an_unavailable_board_still_previews_but_says_duplicates_were_not_ruled_out() {
    let m = registry(&[1], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let b = Board {
        cards: Err("offline".into()),
        reads: Cell::new(0),
    };
    let v = run(&m, &open(), &sel(&key, &snap, &p), &b);
    assert_eq!(
        (v["outcome"].as_str(), v["board"].as_str()),
        (Some("proposed"), Some("unavailable"))
    );
}

#[test]
fn a_changed_answer_is_stale_and_a_hidden_or_unknown_target_is_not_found() {
    let m = registry(&[1, 2], &[], T1);
    let p = repository_entity_id(1);
    let (key, snap) = current(&m, &open(), &p);
    let b = board(vec![]);
    let v = run(&m, &open(), &sel(&key, "old-snapshot", &p), &b);
    assert_eq!(v["outcome"], "stale");
    assert!(v["current_snapshot"].as_str().is_some());
    let p2 = repository_entity_id(2);
    let (k2, s2) = current(&m, &open(), &p2);
    let revoked = Grant(vec!["2", "docs/r2.md"]);
    let hidden = run(&m, &revoked, &sel(&k2, &s2, &p2), &b);
    let unknown = run(&m, &open(), &sel("fill_gap:nope", &snap, &p), &b);
    assert_eq!(hidden["outcome"], "not_found");
    assert_eq!(hidden, unknown);
    assert_eq!(
        b.reads.get(),
        0,
        "the board is not consulted for an unusable selection"
    );
}
