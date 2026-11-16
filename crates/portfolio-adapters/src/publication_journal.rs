//! File-backed `PublicationJournal` (D55): one JSON file, replaced atomically (write a temp
//! file, fsync, rename, fsync the directory), so a crash leaves the old or the new journal,
//! never a torn one. No database schema is involved. The journal records intent, not
//! authority: every replay is rechecked by the store.
use portfolio_app::publish_coordinator::{Intent, PublicationJournal, State};
use portfolio_domain::Result;
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub struct FileJournal {
    path: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    registry_id: String,
    base: Option<String>,
    digest: String,
    /// The exact bytes to publish: a JSON document, so valid UTF-8.
    raw: String,
    state: String,
}

fn state_name(s: State) -> &'static str {
    match s {
        State::Intent => "intent",
        State::Published => "published",
        State::Acked => "acked",
        State::Aborted => "aborted",
    }
}
fn parse_state(s: &str) -> Result<State> {
    Ok(match s {
        "intent" => State::Intent,
        "published" => State::Published,
        "acked" => State::Acked,
        "aborted" => State::Aborted,
        _ => return Err("unknown journal state".into()),
    })
}
fn is_final(s: State) -> bool {
    matches!(s, State::Acked | State::Aborted)
}

impl FileJournal {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn load(&self) -> Result<Vec<Row>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, rows: &[Row]) -> Result<()> {
        let tmp = self.path.with_extension("journal.tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(rows)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &self.path)?;
        sync_dir(&self.path)
    }

    fn intent(row: &Row) -> Intent {
        Intent {
            registry_id: row.registry_id.clone(),
            base: row.base.clone(),
            digest: row.digest.clone(),
            raw: row.raw.clone().into_bytes(),
        }
    }
}

impl PublicationJournal for FileJournal {
    fn pending(&self, registry_id: &str) -> Result<Option<(Intent, State)>> {
        for row in self.load()?.iter().rev() {
            let state = parse_state(&row.state)?;
            if row.registry_id == registry_id && !is_final(state) {
                return Ok(Some((Self::intent(row), state)));
            }
        }
        Ok(None)
    }

    fn record(&mut self, intent: Intent) -> Result<()> {
        let mut rows = self.load()?;
        // Finished intents carry no recovery value; keep the file small.
        rows.retain(|r| parse_state(&r.state).is_ok_and(|s| !is_final(s)));
        rows.push(Row {
            registry_id: intent.registry_id,
            base: intent.base,
            digest: intent.digest,
            raw: String::from_utf8(intent.raw)?,
            state: state_name(State::Intent).into(),
        });
        self.save(&rows)
    }

    fn advance(&mut self, registry_id: &str, digest: &str, state: State) -> Result<()> {
        let mut rows = self.load()?;
        let row = rows
            .iter_mut()
            .rev()
            .find(|r| r.registry_id == registry_id && r.digest == digest)
            .ok_or("unknown intent")?;
        row.state = state_name(state).into();
        self.save(&rows)
    }
}

/// Make the rename durable by fsyncing its directory. Unix only: Windows cannot open a directory
/// with `File::open` (access denied), so there the rename itself is the commit point.
#[cfg(unix)]
fn sync_dir(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}
#[cfg(not(unix))]
fn sync_dir(_: &Path) -> Result<()> {
    Ok(())
}
