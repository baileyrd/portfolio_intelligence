//! Content reads over the Git data API (steps C0-C3 of `mvp-current-access-v1`, D63).
//! One file at one pinned commit, located by commit -> tree chain -> blob and bracketed
//! by an identity check of the stable repository ID (M2). Only the blob is hash-checked;
//! the commit and trees are trusted on the SHAs GitHub echoes. No `/contents`, raw, archive,
//! recursive-tree or archive fallback; symlinks and submodules are refused. `list_pinned` is
//! the one directory discovery: a single non-recursive tree per directory, same fence (D155).
use super::{
    gitobject::{base64_decode, blob_id},
    incremental::unambiguous_value,
    plain, GitHubAccess, GitHubAdapter, GitHubClock, GitHubPacer, GitHubTransport,
};
use portfolio_app::content::{
    ContentRead, ContentReadPort, DirEntry, EntryKind, ListOutcome, ListRequest, TreeListPort,
};
use portfolio_domain::{
    content::{ContentFile, ContentOutcome},
    source::SourceReadError,
};
use serde_json::Value;

type Result<T> = std::result::Result<T, SourceReadError>;
const MAX_DEPTH: usize = 8;
/// Largest blob whose base64 JSON (4/3, plus an escaped newline per 60 characters and
/// the envelope) still fits the 1 MiB response cap. Larger files are `Truncated`.
const MAX_BLOB: u64 = 700 * 1024;

/// A configured repository route, bound to its stable ID.
struct Route {
    id: u64,
    prefix: String,
}

fn hex40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn str_at<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().ok_or(SourceReadError::Unavailable)
}

/// Whether `resolve_branch` will request `branch`: at most eight plain segments. Callers
/// can reject an unsafe name as configuration before any request.
pub fn safe_branch(branch: &str) -> bool {
    branch.split('/').count() <= MAX_DEPTH && branch.split('/').all(plain)
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer>
    GitHubAdapter<T, A, C, P>
{
    /// Route for a configured numeric repository ID. Anything else is not granted.
    fn route(&self, repository_id: &str) -> Result<Route> {
        let id: u64 = repository_id
            .parse()
            .map_err(|_| SourceReadError::Unauthorized)?;
        let (route, _) = self
            .policy
            .repositories
            .iter()
            .find(|(_, v)| **v == id)
            .ok_or(SourceReadError::Unauthorized)?;
        Ok(Route {
            id,
            prefix: format!("/repos/{route}"),
        })
    }
    /// GET and parse. `None` is 404/422 (absent or hidden). 403 is a denial; redirects,
    /// 304 and every other status are unavailability, never followed.
    fn json(&self, path: &str, revision: &str) -> Result<Option<Value>> {
        let response = self.get(path, revision)?;
        match response.status {
            200 => {}
            404 | 422 => return Ok(None),
            401 | 403 => return Err(SourceReadError::Unauthorized),
            _ => return Err(SourceReadError::Unavailable),
        }
        let text = std::str::from_utf8(&response.body).map_err(|_| SourceReadError::Unavailable)?;
        unambiguous_value(text).map(Some)
    }
    /// M2: the route must still name the configured ID, owned by an allowed owner.
    fn verify_identity(&self, route: &Route, revision: &str) -> Result<()> {
        let value = self
            .json(&route.prefix, revision)?
            .ok_or(SourceReadError::Unauthorized)?;
        let owner = value["owner"]["login"]
            .as_str()
            .map(str::to_ascii_lowercase)
            .ok_or(SourceReadError::Unavailable)?;
        if value["id"].as_u64() != Some(route.id) || !self.policy.allowed_owners.contains(&owner) {
            return Err(SourceReadError::Unauthorized);
        }
        Ok(())
    }
    /// M2 -> operation -> M2. A mismatch or denial discards the result.
    fn fenced<R>(
        &self,
        route: &Route,
        revision: &str,
        op: impl FnOnce() -> Result<R>,
    ) -> Result<R> {
        self.verify_identity(route, revision)?;
        let result = op()?;
        self.verify_identity(route, revision)?;
        self.check_revision(revision)?;
        Ok(result)
    }

    /// C0: resolve the configured branch to a full commit SHA, once per acquisition.
    /// The caller pins the result; a later branch move never changes that acquisition.
    pub fn resolve_branch(&self, repository_id: &str, branch: &str) -> Result<String> {
        if !safe_branch(branch) {
            return Err(SourceReadError::Unauthorized);
        }
        let revision = self.revision()?;
        let route = self.route(repository_id)?;
        self.fenced(&route, &revision, || {
            let path = format!("{}/git/ref/heads/{branch}", route.prefix);
            let value = self
                .json(&path, &revision)?
                .ok_or(SourceReadError::Unavailable)?;
            let sha = str_at(&value["object"], "sha")?;
            if value["ref"] != format!("refs/heads/{branch}")
                || value["object"]["type"] != "commit"
                || !hex40(sha)
            {
                return Err(SourceReadError::Unavailable);
            }
            Ok(sha.to_owned())
        })
    }

    /// C1: the root tree SHA of an exact commit. `None` is an absent commit.
    fn root_tree(&self, route: &Route, commit: &str, revision: &str) -> Result<Option<String>> {
        let path = format!("{}/git/commits/{commit}", route.prefix);
        let Some(value) = self.json(&path, revision)? else {
            return Ok(None);
        };
        let root = str_at(&value["tree"], "sha")?;
        if str_at(&value, "sha")? != commit || !hex40(root) {
            return Err(SourceReadError::Unavailable);
        }
        Ok(Some(root.to_owned()))
    }
    /// C2: one non-recursive tree. Omitted or true `truncated` means the listing is incomplete.
    fn tree(&self, route: &Route, sha: &str, revision: &str) -> Result<Value> {
        let path = format!("{}/git/trees/{sha}", route.prefix);
        let value = self
            .json(&path, revision)?
            .ok_or(SourceReadError::Unavailable)?;
        if value["tree"].as_array().is_none()
            || value["truncated"] != false
            || str_at(&value, "sha")? != sha
        {
            return Err(SourceReadError::Unavailable);
        }
        Ok(value)
    }

    /// Entries of one directory at one pinned commit: C1, then one tree per path segment.
    fn list_pinned(
        &self,
        route: &Route,
        request: &ListRequest,
        revision: &str,
    ) -> Result<ListOutcome> {
        let Some(mut tree) = self.root_tree(route, request.commit, revision)? else {
            return Ok(ListOutcome::Missing);
        };
        let segments = request.dir.split('/').filter(|s| !s.is_empty());
        for segment in segments {
            let value = self.tree(route, &tree, revision)?;
            let mut found = value["tree"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["path"] == segment);
            let (entry, extra) = (found.next(), found.next());
            let Some(entry) = entry else {
                return Ok(ListOutcome::Missing);
            };
            if extra.is_some() || !hex40(str_at(entry, "sha")?) {
                return Err(SourceReadError::Unavailable);
            }
            if (str_at(entry, "mode")?, str_at(entry, "type")?) != ("040000", "tree") {
                return Ok(ListOutcome::Missing);
            }
            tree = str_at(entry, "sha")?.to_owned();
        }
        let value = self.tree(route, &tree, revision)?;
        let mut out: Vec<DirEntry> = Vec::new();
        for e in value["tree"].as_array().into_iter().flatten() {
            let (name, mode, kind) = (str_at(e, "path")?, str_at(e, "mode")?, str_at(e, "type")?);
            if !hex40(str_at(e, "sha")?) {
                return Err(SourceReadError::Unavailable);
            }
            let kind = match (mode, kind) {
                ("040000", "tree") if !plain(name) => EntryKind::UnreadableDir,
                _ if !plain(name) => EntryKind::Unsupported,
                ("040000", "tree") => EntryKind::Dir,
                ("100644" | "100755", "blob") => EntryKind::File {
                    size: e["size"].as_u64().ok_or(SourceReadError::Unavailable)?,
                },
                _ => EntryKind::Unsupported,
            };
            out.push(DirEntry {
                name: name.to_owned(),
                kind,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        if out.windows(2).any(|w| w[0].name == w[1].name) {
            return Err(SourceReadError::Unavailable);
        }
        Ok(ListOutcome::Entries(out))
    }

    /// C1-C3 for one file. Absent or unsupported states are outcomes; failures are errors.
    fn read_pinned(
        &self,
        route: &Route,
        request: &ContentRead,
        revision: &str,
    ) -> Result<ContentOutcome> {
        let Some(root) = self.root_tree(route, request.commit, revision)? else {
            return Ok(ContentOutcome::Missing);
        };
        let segments: Vec<&str> = request.path.split('/').collect();
        let mut tree = root;
        for (i, segment) in segments.iter().enumerate() {
            let value = self.tree(route, &tree, revision)?;
            let entries = value["tree"]
                .as_array()
                .ok_or(SourceReadError::Unavailable)?;
            let mut found = entries.iter().filter(|e| e["path"] == *segment);
            let (Some(entry), None) = (found.next(), found.next()) else {
                // No entry is absence; two entries of one name are an ambiguous listing.
                return if entries.iter().any(|e| e["path"] == *segment) {
                    Err(SourceReadError::Unavailable)
                } else {
                    Ok(ContentOutcome::Missing)
                };
            };
            let (mode, kind, id) = (
                str_at(entry, "mode")?,
                str_at(entry, "type")?,
                str_at(entry, "sha")?,
            );
            if !hex40(id) {
                return Err(SourceReadError::Unavailable);
            }
            if matches!(mode, "120000" | "160000") {
                return Ok(ContentOutcome::Unsupported);
            }
            if i + 1 < segments.len() {
                match (mode, kind) {
                    ("040000", "tree") => tree = id.to_owned(),
                    _ => return Ok(ContentOutcome::Missing),
                }
                continue;
            }
            if !matches!((mode, kind), ("100644" | "100755", "blob")) {
                return Ok(ContentOutcome::Unsupported);
            }
            let size = entry["size"].as_u64().ok_or(SourceReadError::Unavailable)?;
            if size > MAX_BLOB.min(request.max_bytes as u64) {
                return Ok(ContentOutcome::Truncated);
            }
            return self.read_blob(route, request, id, size, revision);
        }
        Err(SourceReadError::Unavailable)
    }

    /// C3: the blob proven by C2, checked against its declared size and Git object ID.
    fn read_blob(
        &self,
        route: &Route,
        request: &ContentRead,
        id: &str,
        size: u64,
        revision: &str,
    ) -> Result<ContentOutcome> {
        let path = format!("{}/git/blobs/{id}", route.prefix);
        let value = self
            .json(&path, revision)?
            .ok_or(SourceReadError::Unavailable)?;
        // Any disagreement with the object C2 proved is `hash_mismatch` (CONTENT-READS.md C3).
        if str_at(&value, "sha")? != id
            || str_at(&value, "encoding")? != "base64"
            || value["size"].as_u64() != Some(size)
        {
            return Ok(ContentOutcome::HashMismatch);
        }
        let Some(bytes) = base64_decode(str_at(&value, "content")?) else {
            return Ok(ContentOutcome::HashMismatch);
        };
        if bytes.len() as u64 != size || blob_id(&bytes) != id {
            return Ok(ContentOutcome::HashMismatch);
        }
        match String::from_utf8(bytes) {
            Ok(text) => Ok(ContentOutcome::Found {
                file: ContentFile {
                    repository_id: request.repository_id.into(),
                    path: request.path.into(),
                    commit: request.commit.into(),
                    blob_id: id.into(),
                    text,
                },
            }),
            Err(_) => Ok(ContentOutcome::Unsupported),
        }
    }
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer> ContentReadPort
    for GitHubAdapter<T, A, C, P>
{
    /// `repository_id` is the decimal stable ID of a configured route. The grant is read
    /// again for every call: nothing is cached across reads (D43).
    fn read(&self, request: &ContentRead) -> Result<ContentOutcome> {
        if request.scope != &self.policy.scope || !hex40(request.commit) {
            return Err(SourceReadError::Unauthorized);
        }
        let revision = self.revision()?;
        let route = self.route(request.repository_id)?;
        let segments: Vec<&str> = request.path.split('/').collect();
        if segments.len() > MAX_DEPTH || !segments.iter().all(|s| plain(s)) {
            return Ok(ContentOutcome::Unsupported);
        }
        self.fenced(&route, &revision, || {
            self.read_pinned(&route, request, &revision)
        })
    }
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer> TreeListPort
    for GitHubAdapter<T, A, C, P>
{
    /// One directory of one pinned commit, behind the same identity fence and per-call grant
    /// as `read`. `dir` is `""` for the root. Never recursive (D63, D155).
    fn list(&self, request: &ListRequest) -> Result<ListOutcome> {
        if request.scope != &self.policy.scope || !hex40(request.commit) {
            return Err(SourceReadError::Unauthorized);
        }
        let revision = self.revision()?;
        let route = self.route(request.repository_id)?;
        let segments: Vec<&str> = request.dir.split('/').filter(|s| !s.is_empty()).collect();
        if segments.len() > MAX_DEPTH || !segments.iter().all(|s| plain(s)) {
            return Ok(ListOutcome::Missing);
        }
        self.fenced(&route, &revision, || {
            self.list_pinned(&route, request, &revision)
        })
    }
}
