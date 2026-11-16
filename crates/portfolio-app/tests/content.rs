use portfolio_app::content::*;
use portfolio_domain::content::*;
use portfolio_domain::source::{SourceKind, SourceReadError, SourceScope};
use std::collections::BTreeMap;

struct Fake(BTreeMap<&'static str, Result<ContentOutcome, SourceReadError>>);
impl ContentReadPort for Fake {
    fn read(&self, r: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
        self.0
            .get(r.path)
            .cloned()
            .unwrap_or(Ok(ContentOutcome::Missing))
    }
}
fn found(path: &str, text: &str) -> Result<ContentOutcome, SourceReadError> {
    Ok(ContentOutcome::Found {
        file: ContentFile {
            repository_id: "repo-a".into(),
            path: path.into(),
            commit: "c1".into(),
            blob_id: "b".into(),
            text: text.into(),
        },
    })
}
fn run(port: Fake, paths: &[&str], max_files: usize, max_bytes: usize) -> Extraction {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "scope".into(),
    };
    let paths: Vec<String> = paths.iter().map(|s| s.to_string()).collect();
    extract_repository(
        &port,
        &scope,
        "repo-a",
        "c1",
        &paths,
        Limits {
            max_files,
            max_bytes_per_file: max_bytes,
        },
    )
}
const DOC: &str = "## Capabilities\n- `gw`: Gateway\n";
fn kinds(e: &Extraction) -> Vec<(&str, GapKind)> {
    e.gaps.iter().map(|g| (g.path.as_str(), g.kind)).collect()
}
#[test]
fn reads_selected_files_and_reports_every_non_success_distinctly() {
    let port = Fake(BTreeMap::from([
        ("README.md", found("README.md", DOC)),
        ("docs/down.md", Err(SourceReadError::Unavailable)),
        ("docs/trunc.md", Ok(ContentOutcome::Truncated)),
        ("docs/unsup.md", Ok(ContentOutcome::Unsupported)),
        ("docs/hash.md", Ok(ContentOutcome::HashMismatch)),
        ("docs/wrong.md", found("docs/other.md", DOC)),
    ]));
    let e = run(
        port,
        &[
            "README.md",
            "docs/down.md",
            "docs/gone.md",
            "docs/trunc.md",
            "docs/unsup.md",
            "docs/hash.md",
            "docs/wrong.md",
        ],
        10,
        4096,
    );
    assert_eq!(e.candidates.len(), 1);
    assert_eq!(
        kinds(&e),
        [
            ("docs/down.md", GapKind::Unavailable),
            ("docs/gone.md", GapKind::Missing),
            ("docs/hash.md", GapKind::HashMismatch),
            ("docs/trunc.md", GapKind::Truncated),
            ("docs/unsup.md", GapKind::Unsupported),
            ("docs/wrong.md", GapKind::WrongRevision),
        ]
    );
}
#[test]
fn oversize_file_and_file_count_are_bounded() {
    let big = format!("{DOC}{}", "x".repeat(100));
    let port = Fake(BTreeMap::from([
        ("README.md", found("README.md", &big)),
        ("docs/a.md", found("docs/a.md", DOC)),
    ]));
    let e = run(port, &["README.md", "docs/a.md", "docs/b.md"], 2, 50);
    assert!(
        e.candidates.iter().all(|c| c.evidence.path != "README.md"),
        "oversize file is never parsed"
    );
    assert!(kinds(&e).contains(&("README.md", GapKind::Truncated)));
    assert!(kinds(&e).contains(&("docs/b.md", GapKind::OverFileLimit)));
}
#[test]
fn no_usable_files_yields_a_gap_not_invented_capabilities() {
    let e = run(
        Fake(BTreeMap::new()),
        &["src/lib.rs", "Cargo.toml"],
        5,
        4096,
    );
    assert!(e.candidates.is_empty());
    assert_eq!(kinds(&e), [("", GapKind::NoDocs)]);
    let e = run(
        Fake(BTreeMap::from([(
            "README.md",
            found("README.md", "# Just a title\n"),
        )])),
        &["README.md"],
        5,
        4096,
    );
    assert_eq!(kinds(&e), [("README.md", GapKind::NoCapabilitySection)]);
}
#[test]
fn denied_read_stops_further_reads_but_names_every_unread_file() {
    let port = Fake(BTreeMap::from([
        ("README.md", found("README.md", DOC)),
        ("docs/a.md", Err(SourceReadError::Unauthorized)),
        ("docs/b.md", found("docs/b.md", DOC)),
        ("docs/c.md", found("docs/c.md", DOC)),
    ]));
    let e = run(
        port,
        &["README.md", "docs/a.md", "docs/b.md", "docs/c.md"],
        5,
        4096,
    );
    // b and c were not read (they would add candidates) but each still has a gap (D74).
    assert_eq!(e.candidates.len(), 1);
    assert_eq!(
        kinds(&e),
        [
            ("docs/a.md", GapKind::Denied),
            ("docs/b.md", GapKind::Denied),
            ("docs/c.md", GapKind::Denied),
        ]
    );
    assert!(e.gaps.iter().all(|g| g.line.is_none()));
}
#[test]
fn gap_list_is_bounded_and_paths_sanitised() {
    let bad: Vec<String> = (0..300)
        .map(|i| format!("/x\u{1b}[31m{i}{}", "a".repeat(500)))
        .collect();
    let refs: Vec<&str> = bad.iter().map(String::as_str).collect();
    let e = run(Fake(BTreeMap::new()), &refs, 5, 4096);
    assert_eq!(e.gaps.len(), MAX_GAPS);
    assert_eq!(e.gaps.last().map(|g| g.kind), Some(GapKind::TooManyGaps));
    assert!(e
        .gaps
        .iter()
        .all(|g| g.path.chars().count() <= 256 && !g.path.chars().any(char::is_control)));
}
#[test]
fn long_selected_path_is_kept_whole_in_read_failure_gaps() {
    let long = format!("docs/{}.md", "a".repeat(240));
    let e = run(Fake(BTreeMap::new()), &[long.as_str()], 5, 4096);
    assert_eq!(kinds(&e), [(long.as_str(), GapKind::Missing)]);
}
#[test]
fn gap_overflow_never_drops_a_later_failure() {
    let bad: String = (0..150).map(|i| format!("- `bad id {i}`\n")).collect();
    let readme: &'static str = Box::leak(format!("## Capabilities\n{bad}").into_boxed_str());
    let port = Fake(BTreeMap::from([
        ("README.md", found("README.md", readme)),
        ("docs/z_denied.md", Err(SourceReadError::Unauthorized)),
        ("docs/down.md", Err(SourceReadError::Unavailable)),
    ]));
    let e = run(
        port,
        &["README.md", "docs/z_denied.md", "docs/down.md"],
        5,
        1 << 16,
    );
    let k = kinds(&e);
    assert_eq!(k.len(), MAX_GAPS + 2);
    assert_eq!(
        k[MAX_GAPS - 1..],
        [
            ("docs/down.md", GapKind::Unavailable),
            ("docs/z_denied.md", GapKind::Denied),
            ("", GapKind::TooManyGaps),
        ]
    );
}
