//! Incremental reads reuse the merged allowlist, row and Link validators.
use super::*;
use portfolio_app::sync::*;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;

fn etag_valid(value: &str) -> bool {
    let quoted = value.strip_prefix("W/").unwrap_or(value);
    value.len() <= 1024
        && quoted.len() >= 2
        && quoted.starts_with('"')
        && quoted.ends_with('"')
        && quoted[1..quoted.len() - 1]
            .bytes()
            .all(|b| b == 0x21 || (0x23..=0x7e).contains(&b))
}
// Validate the raw tree before Value can overwrite duplicate object members.
// Keys are decoded by serde, so escaped-equivalent names are duplicates too.
// RawValue's private marker would make Value reparse an opaque JSON string;
// reject it at every depth so no retained bytes bypass this validation pass.
struct UniqueKeys;
impl<'de> DeserializeSeed<'de> for UniqueKeys {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for UniqueKeys {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON with unique decoded object keys")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        let mut keys = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if key == "$serde_json::private::RawValue" {
                return Err(de::Error::custom("reserved JSON member"));
            }
            if !keys.insert(key) {
                return Err(de::Error::custom("duplicate JSON member"));
            }
            map.next_value_seed(UniqueKeys)?;
        }
        Ok(())
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        while seq.next_element_seed(UniqueKeys)?.is_some() {}
        Ok(())
    }
    fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }
}
pub(super) fn unambiguous_value(raw: &str) -> SyncResult<Value> {
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    UniqueKeys
        .deserialize(&mut deserializer)
        .map_err(|_| SourceReadError::Unavailable)?;
    deserializer
        .end()
        .map_err(|_| SourceReadError::Unavailable)?;
    serde_json::from_str(raw).map_err(|_| SourceReadError::Unavailable)
}

fn echoes(value: &Value, token: &str) -> bool {
    match value {
        Value::String(s) => s.contains(token),
        Value::Array(a) => a.iter().any(|v| echoes(v, token)),
        Value::Object(o) => o.iter().any(|(k, v)| k.contains(token) || echoes(v, token)),
        _ => false,
    }
}
/// The sync binding over a policy and grant revision. Needs no credential, so offline readers
/// (agent-query) can check a stored document against the current configuration; the adapter's
/// `binding` is this plus a check that the revision does not echo the token.
pub fn sync_binding(policy: &GitHubPolicy, revision: &str) -> String {
    sha(format!("github-sync-v3:{policy:?}:{revision:?}").as_bytes())
}
impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer> SyncSource
    for GitHubAdapter<T, A, C, P>
{
    fn binding(&self) -> SyncResult<String> {
        let revision = self.revision()?;
        if revision.contains(self.credential.bearer()) {
            return Err(SourceReadError::Unauthorized);
        }
        Ok(sync_binding(&self.policy, &revision))
    }
    fn verify(&self, binding: &str) -> SyncResult<()> {
        if self.binding()? != binding {
            return Err(SourceReadError::Unauthorized);
        }
        Ok(())
    }
    fn endpoints(&self) -> Vec<String> {
        self.policy
            .organizations
            .iter()
            .map(|o| format!("/orgs/{o}/repos"))
            .chain(
                self.policy
                    .public_users
                    .iter()
                    .map(|o| format!("/users/{o}/repos")),
            )
            .chain(
                self.policy
                    .repositories
                    .keys()
                    .map(|r| format!("/repos/{r}")),
            )
            .collect()
    }
    fn fetch(&self, endpoint: &str, page: u32, etag: Option<&str>) -> Result<Refresh, FetchError> {
        if !self.endpoints().iter().any(|e| e == endpoint) || !(1..=MAX_PAGES).contains(&page) {
            return Err(SourceReadError::Unauthorized.into());
        }
        let explicit = endpoint.starts_with("/repos/");
        if explicit && page != 1 {
            return Err(SourceReadError::Unavailable.into());
        }
        if etag.is_some_and(|e| !etag_valid(e) || e.contains(self.credential.bearer())) {
            return Err(SourceReadError::Unavailable.into());
        }
        let revision = self.revision()?;
        let path = if explicit {
            endpoint.to_string()
        } else {
            page_path(endpoint, page)
        };
        let url = format!("{ORIGIN}{path}");
        let request = MetadataRequest {
            url: url.clone(),
            if_none_match: etag.map(str::to_owned),
        };
        let response = self.send(&request, &revision)?;
        if response.body.len() > MAX_BODY
            || response
                .body
                .windows(self.credential.0.len())
                .any(|b| b == self.credential.0.as_bytes())
            || response
                .link
                .as_ref()
                .is_some_and(|s| s.contains(self.credential.bearer()))
            || response
                .etag
                .as_ref()
                .is_some_and(|e| !etag_valid(e) || e.contains(self.credential.bearer()))
        {
            return Err(SourceReadError::Unavailable.into());
        }
        match response.status {
            401 => return Err(SourceReadError::Unauthorized.into()),
            304 => {
                if etag.is_none() || !response.body.is_empty() || response.link.is_some() {
                    return Err(SourceReadError::Unavailable.into());
                }
                return Ok(Refresh::NotModified {
                    etag: response.etag,
                    checked_at: self.clock.now(),
                });
            }
            200 => {}
            // Access loss leaves prior evidence intact and this page uncommitted;
            // it can never become an empty successful page or a deletion.
            403 | 404 | 301 | 302 | 307 | 308 => {
                return Err(FetchError::Interrupted(Interruption::Inaccessible))
            }
            _ => return Err(FetchError::Interrupted(Interruption::Unavailable)),
        }
        let has_next = if explicit {
            if response.link.is_some() {
                return Err(SourceReadError::Unavailable.into());
            }
            false
        } else {
            has_next(response.link.as_deref(), endpoint, page)?
        };
        if page == MAX_PAGES && has_next {
            return Err(SourceReadError::Unavailable.into());
        }
        let raw: Vec<Box<RawValue>> = if explicit {
            vec![serde_json::from_slice(&response.body).map_err(|_| SourceReadError::Unavailable)?]
        } else {
            serde_json::from_slice(&response.body).map_err(|_| SourceReadError::Unavailable)?
        };
        if raw.len() > 100 {
            return Err(SourceReadError::Unavailable.into());
        }
        let response_sha256 = sha(&response.body);
        let retrieved_at = self.clock.now();
        let mut records = Vec::new();
        let mut unavailable = BTreeSet::new();
        for raw in raw {
            let value = unambiguous_value(raw.get())?;
            if let Some(row) = self.row(&value, &response_sha256, &retrieved_at, &path)? {
                if explicit && self.policy.repositories.get(&endpoint[7..]) != Some(&row.id) {
                    return Err(SourceReadError::Unavailable.into());
                }
                // Raw retained rows may contain arbitrary strings, so scan decoded
                // fields as well as wire bytes before preserving them.
                if echoes(&value, self.credential.bearer()) {
                    return Err(SourceReadError::Unavailable.into());
                }
                records.push(SyncRecord {
                    id: row.id,
                    raw_json: raw.get().into(),
                    content_sha256: sha(
                        &serde_json::to_vec(&value).map_err(|_| SourceReadError::Unavailable)?
                    ),
                    response_sha256: response_sha256.clone(),
                    response_url: url.clone(),
                    retrieved_at: retrieved_at.clone(),
                });
            } else if let Some(id) = value["id"]
                .as_u64()
                .filter(|id| self.policy.repository_ids.contains(id))
            {
                unavailable.insert(id);
            }
        }
        self.check_revision(&revision)?;
        Ok(Refresh::Modified(SyncPage {
            etag: response.etag,
            response_sha256,
            response_url: url,
            retrieved_at,
            has_next,
            records,
            unavailable: unavailable.into_iter().collect(),
        }))
    }
}
