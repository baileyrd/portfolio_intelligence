use portfolio_app::dossier::DossierPolicy;
use portfolio_app::overlap::CandidatePolicy;
use portfolio_app::recommendation::recommendation_for;
use portfolio_domain::content::*;
use portfolio_domain::dossier::OwnerDecision;
use portfolio_domain::overlap::RepoFacts;

fn caps(repo: &str, body: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repo.into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b".into(),
        text: format!("## Capabilities\n{body}\n"),
    })
    .0
}
struct P(Option<&'static str>);
impl CandidatePolicy for P {
    fn can_read(&self, c: &Candidate) -> bool {
        Some(c.repository_id.as_str()) != self.0
    }
    fn is_stale(&self, _: &Candidate) -> bool {
        false
    }
    fn can_read_facts(&self, f: &RepoFacts) -> bool {
        Some(f.repository_id.as_str()) != self.0
    }
}
impl DossierPolicy for P {
    fn can_read_decision(&self, d: &OwnerDecision) -> bool {
        self.0.is_none_or(|h| !d.repositories.contains(h))
    }
}
#[test]
fn revoked_repository_gives_the_same_answer_as_a_nonexistent_one() {
    let mut all = caps(
        "repo-a",
        "- `gw`: Routes incoming HTTP requests to services",
    );
    all.extend(caps(
        "repo-b",
        "- `rt`: Routes incoming HTTP requests to services",
    ));
    let pair = (
        "docs-capabilities/1/repo-a/gw",
        "docs-capabilities/1/repo-b/rt",
    );
    let seen = recommendation_for(&all, &[], &[], &P(None), pair).unwrap();
    assert!(seen.action.is_some() && seen.notice.starts_with("Advisory only"));
    let hidden = recommendation_for(&all, &[], &[], &P(Some("repo-b")), pair);
    let never = recommendation_for(&all[..1], &[], &[], &P(None), pair);
    assert_eq!(hidden, never);
    assert!(hidden.is_none());
}
