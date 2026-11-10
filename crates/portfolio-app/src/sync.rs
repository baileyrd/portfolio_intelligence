//! One-page-at-a-time ingestion. Persisted state is evidence, never authorization.
use portfolio_domain::source::SourceReadError;
use serde::{Deserialize, Serialize};

pub type SyncResult<T> = Result<T, SourceReadError>;
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub generation: u64,
    /// Zero is used only by Default; the first request is page one.
    pub next_page: u32,
    pub complete: bool,
}
impl Checkpoint {
    pub fn request_page(&self) -> u32 {
        if self.complete {
            1
        } else {
            self.next_page.max(1)
        }
    }
    pub fn advance(&self, has_next: bool) -> Self {
        Self {
            generation: self.generation + u64::from(self.complete),
            next_page: self.request_page() + u32::from(has_next),
            complete: !has_next,
        }
    }
}
/// Exact authorized row bytes plus exact response provenance. No source revision
/// is invented: response_sha256 is integrity, content_sha256 is analysis identity.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SyncRecord {
    pub id: u64,
    pub raw_json: String,
    pub content_sha256: String,
    pub response_sha256: String,
    pub response_url: String,
    pub retrieved_at: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SyncPage {
    pub etag: Option<String>,
    pub response_sha256: String,
    pub response_url: String,
    pub retrieved_at: String,
    pub has_next: bool,
    pub records: Vec<SyncRecord>,
    /// Known configured IDs observed outside owner scope, never deletion claims.
    pub unavailable: Vec<u64>,
}
pub enum Refresh {
    Modified(SyncPage),
    /// The server validated precisely the supplied representation. No new body.
    NotModified {
        etag: Option<String>,
        checked_at: String,
    },
}
pub trait SyncSource {
    /// Must bind scope, full policy, parser version and current external grant.
    fn binding(&self) -> SyncResult<String>;
    fn verify(&self, binding: &str) -> SyncResult<()>;
    /// Configured endpoints only, in deterministic order.
    fn endpoints(&self) -> Vec<String>;
    fn fetch(&self, endpoint: &str, page: u32, etag: Option<&str>) -> SyncResult<Refresh>;
}
pub trait SyncStore {
    fn checkpoint(&self, binding: &str, endpoint: &str) -> SyncResult<Checkpoint>;
    fn cached(&self, binding: &str, endpoint: &str, page: u32) -> SyncResult<Option<SyncPage>>;
    /// Atomically persist evidence, deduplicated analysis inputs, page cache and
    /// checkpoint, with compare-and-set against expected. Verify before commit;
    /// any failure must roll everything back. Return count of NEW analysis inputs.
    fn commit(
        &mut self,
        binding: &str,
        endpoint: &str,
        expected: &Checkpoint,
        page: &SyncPage,
        checked_at: &str,
        verify: &dyn Fn() -> SyncResult<()>,
    ) -> SyncResult<usize>;
}
#[derive(Debug, Default, Eq, PartialEq)]
pub struct SyncProgress {
    pub committed_pages: usize,
    pub new_inputs: usize,
    pub not_modified: usize,
}
/// Bounded by the source's configured endpoint/page limits. On error previously
/// committed pages remain; no partial-success or absence/deletion result is emitted.
pub fn synchronize(
    source: &impl SyncSource,
    store: &mut impl SyncStore,
) -> SyncResult<SyncProgress> {
    let binding = source.binding()?;
    let mut progress = SyncProgress::default();
    for endpoint in source.endpoints() {
        loop {
            source.verify(&binding)?;
            let expected = store.checkpoint(&binding, &endpoint)?;
            let cached = store.cached(&binding, &endpoint, expected.request_page())?;
            let response = source.fetch(
                &endpoint,
                expected.request_page(),
                cached.as_ref().and_then(|p| p.etag.as_deref()),
            )?;
            source.verify(&binding)?;
            let (page, checked_at) = match response {
                Refresh::Modified(page) => {
                    let at = page.retrieved_at.clone();
                    (page, at)
                }
                Refresh::NotModified { etag, checked_at } => {
                    let mut page = cached
                        .filter(|p| p.etag.is_some())
                        .ok_or(SourceReadError::Unavailable)?;
                    if let Some(etag) = etag {
                        page.etag = Some(etag);
                    }
                    progress.not_modified += 1;
                    (page, checked_at)
                }
            };
            progress.new_inputs +=
                store.commit(&binding, &endpoint, &expected, &page, &checked_at, &|| {
                    source.verify(&binding)
                })?;
            progress.committed_pages += 1;
            if !page.has_next {
                break;
            }
        }
    }
    source.verify(&binding)?;
    Ok(progress)
}
