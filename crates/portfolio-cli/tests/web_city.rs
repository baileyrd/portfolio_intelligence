//! The vendored three.js build must match its recorded checksum (D62), and the
//! page must stay self-contained: no CDN, no module graph, no build step.
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn web(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../web/city")
        .join(file)
}

#[test]
fn vendored_three_matches_recorded_checksum() {
    let checksums = std::fs::read_to_string(web("CHECKSUMS")).unwrap();
    let entries: Vec<(&str, &str)> = checksums
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| line.split_once("  ").unwrap())
        .collect();
    assert_eq!(entries.len(), 1, "exactly one vendored file is approved");
    let (expected, name) = entries[0];
    let actual: String = Sha256::digest(std::fs::read(web(name)).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(actual, expected, "{name} differs from CHECKSUMS");
    assert!(web("THREE-LICENSE").exists());
}

#[test]
fn page_loads_only_the_vendored_script() {
    let page = std::fs::read_to_string(web("index.html")).unwrap();
    let sources: Vec<&str> = page
        .match_indices("src=\"")
        .map(|(at, pattern)| {
            let rest = &page[at + pattern.len()..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    assert_eq!(sources, ["three.min.js"]);
    for remote in [
        "<link",
        "import ",
        "type=\"module\"",
        "//cdn",
        "unpkg",
        "jsdelivr",
    ] {
        assert!(!page.contains(remote), "page must not reference {remote}");
    }
}
