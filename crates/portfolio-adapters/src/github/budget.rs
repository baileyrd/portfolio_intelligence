//! An HTTP request budget around any transport (#1742, D159). Every attempt counts, retries
//! included, because each is a real request. When the budget is spent no further request is made
//! and the shared flag is set, so the caller can abort the whole run instead of writing a result
//! whose later reads failed for a reason that is not about the files.
use super::{GitHubCredential, GitHubTransport, MetadataRequest, MetadataResponse, TransportError};
use std::cell::Cell;

pub struct Budgeted<'a, T> {
    inner: T,
    limit: usize,
    used: &'a Cell<usize>,
    exceeded: &'a Cell<bool>,
}

impl<'a, T> Budgeted<'a, T> {
    /// `used` counts requests made; `exceeded` is set the first time one is refused.
    pub fn new(inner: T, limit: usize, used: &'a Cell<usize>, exceeded: &'a Cell<bool>) -> Self {
        Self {
            inner,
            limit,
            used,
            exceeded,
        }
    }
}

impl<T: GitHubTransport> GitHubTransport for Budgeted<'_, T> {
    fn get(
        &self,
        request: &MetadataRequest,
        credential: &GitHubCredential,
    ) -> Result<MetadataResponse, TransportError> {
        if self.used.get() >= self.limit {
            self.exceeded.set(true);
            return Err(TransportError::Failed);
        }
        self.used.set(self.used.get() + 1);
        self.inner.get(request, credential)
    }
}
