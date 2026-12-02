use portfolio_app::dossier::*;
use portfolio_app::overlap::CandidatePolicy;
use portfolio_domain::content::*;
use portfolio_domain::dossier::{Action, OwnerDecision};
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
fn hidden_or_unknown_pairs_are_indistinguishable_and_leave_no_trace() {
    let mut all = caps(
        "repo-a",
        "- `gw`: Routes incoming HTTP requests to services",
    );
    all.extend(caps(
        "repo-b",
        "- `rt`: Routes incoming HTTP requests to services",
    ));
    let (ca, cb) = (
        "docs-capabilities/1/repo-a/gw",
        "docs-capabilities/1/repo-b/rt",
    );
    let dec = [OwnerDecision {
        id: "D1".into(),
        repositories: ["repo-a".to_string(), "repo-b".to_string()].into(),
        text: "t".into(),
        stance: Action::Retain,
        source: "s".into(),
    }];
    let seen = dossier_for(&all, &[], &dec, &P(None), (cb, ca)).unwrap();
    assert_eq!(seen.decisions.len(), 1);
    let hidden = dossier_for(&all, &[], &dec, &P(Some("repo-b")), (ca, cb));
    let unknown = dossier_for(
        &all,
        &[],
        &dec,
        &P(None),
        (ca, "docs-capabilities/1/repo-b/zz"),
    );
    assert_eq!(hidden, unknown);
    assert!(hidden.is_none());
}
