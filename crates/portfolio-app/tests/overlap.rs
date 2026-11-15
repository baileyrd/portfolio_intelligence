use portfolio_app::overlap::*;
use portfolio_domain::content::*;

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
struct Policy {
    hidden: Option<&'static str>,
}
impl CandidatePolicy for Policy {
    fn can_read(&self, c: &Candidate) -> bool {
        Some(c.repository_id.as_str()) != self.hidden
    }
    fn is_stale(&self, _: &Candidate) -> bool {
        false
    }
}
const GW: &str = "## Capabilities\n- `gw`: Routes incoming HTTP requests to services\n";
#[test]
fn revoked_source_leaves_no_trace_and_matches_a_world_where_it_never_existed() {
    let mut all = cands("repo-a", GW);
    all.extend(cands("repo-b", GW));
    all.extend(cands("repo-c", GW));
    let seen = overlap_candidates(&all, &Policy { hidden: None }, 10);
    assert_eq!(seen.items.len(), 3);
    let hidden = overlap_candidates(
        &all,
        &Policy {
            hidden: Some("repo-c"),
        },
        10,
    );
    let never: Vec<Candidate> = all
        .iter()
        .filter(|c| c.repository_id != "repo-c")
        .cloned()
        .collect();
    assert_eq!(
        hidden,
        overlap_candidates(&never, &Policy { hidden: None }, 10)
    );
    assert_eq!(hidden.items.len(), 1);
    assert!(!format!("{hidden:?}").contains("repo-c"));
}
