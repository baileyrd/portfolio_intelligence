//! Shared fixture repository for Cargo tests: a `fixtures/cargo/<name>` directory read as one repository.
#![allow(dead_code)]
use portfolio_app::content::{ContentRead, ContentReadPort};
use portfolio_domain::content::{ContentFile, ContentOutcome};
use portfolio_domain::source::SourceReadError;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const COMMIT: &str = "c1";

/// A fixture directory as one repository at `COMMIT`; the blob id is the path (opaque).
pub struct Repo(pub BTreeMap<String, String>);

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_str().unwrap().to_string();
            out.insert(rel, fs::read_to_string(&p).unwrap());
        }
    }
}

pub fn fixture(name: &str) -> Repo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/cargo")
        .join(name);
    let mut files = BTreeMap::new();
    walk(&root, &root, &mut files);
    Repo(files)
}

impl ContentReadPort for Repo {
    fn read(&self, r: &ContentRead) -> Result<ContentOutcome, SourceReadError> {
        Ok(match self.0.get(r.path) {
            None => ContentOutcome::Missing,
            Some(t) => ContentOutcome::Found {
                file: ContentFile {
                    repository_id: r.repository_id.into(),
                    path: r.path.into(),
                    commit: r.commit.into(),
                    blob_id: format!("blob:{}", r.path),
                    text: t.clone(),
                },
            },
        })
    }
}
