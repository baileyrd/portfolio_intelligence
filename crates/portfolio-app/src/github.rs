//! Metadata-only GitHub discovery boundary, independent of HTTP and persistence.
use portfolio_domain::source::{SourceMissingness, SourceReadError, SourceScope};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitHubRepository {
    /// GitHub's numeric identity, never the mutable owner/name.
    pub id: u64,
    pub owner: String,
    pub name: String,
    pub private: bool,
    pub archived: bool,
    pub fork: bool,
    pub scope: SourceScope,
    /// Exact metadata response digest; this is not a Git commit revision.
    pub response_sha256: String,
    /// Exact configured REST request URL, without credentials.
    pub response_url: String,
    pub retrieved_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitHubDiscovery {
    pub scope: SourceScope,
    pub repositories: Vec<GitHubRepository>,
    /// Includes configured identities that were not visible; never a deletion claim.
    pub missing: Vec<(u64, SourceMissingness)>,
}

pub trait GitHubMetadataPort {
    fn discover(&self) -> Result<GitHubDiscovery, SourceReadError>;
}
