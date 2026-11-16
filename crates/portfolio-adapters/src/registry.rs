//! Separate local registry destination. V1 databases are never upgraded in place.
//! Projections are rebuildable indexes, not grants, authority, or canonical selections.
use crate::read_fixture;
use portfolio_app::{
    registry::{envelope_digest, DecisionAuthority, RegistryAccess, RegistryModel},
    registry_store::RegistryStore,
    registry_transition::V1Transition,
};
use portfolio_domain::{registry::*, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::Path};

const APPLICATION_ID: i64 = 0x50495232;
const VERSION: i64 = 2;
const MIGRATIONS: [&str; 2] = [
    include_str!("migrations/registry-1.sql"),
    include_str!("migrations/registry-2.sql"),
];
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn word(value: &serde_json::Value) -> Result<&str> {
    value.as_str().ok_or_else(|| "expected enum string".into())
}
fn envelope(raw: &[u8], expected: &str) -> Result<Envelope> {
    if digest(raw) != expected {
        return Err("registry snapshot integrity failure".into());
    }
    let e: Envelope = serde_json::from_slice(raw)?;
    e.validate()?;
    if e.illustrative {
        return Err("illustrative snapshot cannot be persisted".into());
    }
    Ok(e)
}

fn crosswalk_digest(t: &V1Transition) -> Result<String> {
    let values = t
        .mappings()
        .iter()
        .map(|m| serde_json::json!([m.kind, m.old_id, m.new_id]))
        .collect::<Vec<_>>();
    Ok(digest(&serde_json::to_vec(&values)?))
}

pub struct RegistrySqliteStore {
    connection: Connection,
}
impl RegistrySqliteStore {
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path)?;
        let version: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let app: i64 = c.pragma_query_value(None, "application_id", |r| r.get(0))?;
        // Do not change journal mode, schema, data or version before compatibility checks.
        if version > VERSION
            || (version != 0 && app != APPLICATION_ID)
            || (app != 0 && app != APPLICATION_ID)
        {
            return Err("unsupported registry database; use a separate destination for v1".into());
        }
        if version == 0 {
            let tables: i64 = c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            if tables != 0 {
                return Err("destination is not empty".into());
            }
        } else {
            verify_migrations(&c, version)?;
        }
        c.execute_batch("PRAGMA foreign_keys=ON;")?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for v in version..VERSION {
            tx.execute_batch(MIGRATIONS[v as usize])?;
            tx.execute(
                "INSERT INTO migration_history VALUES(?1,?2)",
                params![v + 1, digest(MIGRATIONS[v as usize].as_bytes())],
            )?;
        }
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", VERSION)?;
        // Upgrading an older destination also reconstructs its indexes in this transaction.
        if version == 1 {
            for (id, e) in validated_history(&tx)? {
                project(&tx, id, &e)?;
            }
        }
        tx.commit()?;
        verify_migrations(&c, VERSION)?;
        Ok(Self { connection: c })
    }
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let version: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let app: i64 = c.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if version != VERSION || app != APPLICATION_ID {
            return Err("unsupported registry database".into());
        }
        verify_migrations(&c, VERSION)?;
        Ok(Self { connection: c })
    }

    /// Explicit, atomic preservation/publication, never an automatic semantic conversion.
    /// Caller supplies the destination envelope and crosswalk. Unconverted v1 assertions
    /// must remain explicitly missing; no names, URLs, lifecycle or capabilities are guessed.
    /// The source fixture/artifacts are verified and read only. Existing source DBs are untouched.
    pub fn publish_v1_transition(
        &mut self,
        transition: &V1Transition,
        fixture: &Path,
        destination: &[u8],
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool> {
        if std::fs::read(fixture)? != transition.original_bytes() {
            return Err("transition does not match exact source fixture".into());
        }
        let old = read_fixture(fixture)?;
        let original: portfolio_domain::Portfolio =
            serde_json::from_slice(transition.original_bytes())?;
        if serde_json::to_value(&old)? != serde_json::to_value(&original)? {
            return Err("fixture changed during migration".into());
        }
        let next: Envelope = serde_json::from_slice(destination)?;
        if next.registry_id != transition.registry_id() {
            return Err("crosswalk registry mismatch".into());
        }
        // These are evidence-backed identity candidates, not converted classifications.
        for m in transition.mappings() {
            if !next
                .entities
                .iter()
                .any(|e| e.id == m.new_id && e.kind == m.kind)
                || !next.missing.iter().any(|v| {
                    v.subject.as_ref() == Some(&m.new_id)
                        && v.dimension == "v1 assertions not converted"
                        && v.reason == portfolio_domain::source::SourceMissingness::Unsupported
                })
            {
                return Err(
                    "mapped destination candidate or explicit conversion missingness absent".into(),
                );
            }
        }
        // Require an explicit exact evidence association, including source identity and grants.
        for e in &old.evidence {
            if !next.evidence.iter().any(|v| {
                v.source.source == portfolio_domain::source::SourceKind::GitHub
                    && v.source.record_id == format!("{}:{}", e.repository_id, e.path)
                    && v.source.revision.as_ref() == Some(&e.revision)
                    && v.source.locator.as_ref() == Some(&e.url)
                    && v.retrieved_at == e.retrieved_at
                    && v.raw_content == e.content
            }) {
                return Err("exact v1 evidence mapping missing".into());
            }
        }
        let base = fixture.parent().ok_or("fixture parent missing")?;
        let artifacts = old
            .evidence
            .iter()
            .map(|e| {
                let bytes = std::fs::read(base.join(&e.artifact))?;
                if digest(&bytes) != e.sha256 {
                    return Err("artifact changed during migration".into());
                }
                Ok((e.id.clone(), e.sha256.clone(), bytes))
            })
            .collect::<Result<Vec<_>>>()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        verify_legacy(&tx)?;
        let (id, inserted) = publish(&tx, destination, access, authority)?;
        let existing: Option<(String, Vec<u8>, i64)> = tx
            .query_row(
                "SELECT registry_id,payload,destination_id FROM legacy_inputs WHERE digest=?1",
                [transition.digest()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((registry, bytes, destination_id)) = existing {
            if registry != transition.registry_id()
                || bytes != transition.original_bytes()
                || destination_id != id
            {
                return Err("legacy publication collision".into());
            }
            verify_legacy(&tx)?;
            let mut stmt=tx.prepare("SELECT kind,old_id,new_id FROM identity_crosswalk WHERE digest=?1 ORDER BY old_id,kind")?;
            let actual = stmt
                .query_map([transition.digest()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let expected = transition
                .mappings()
                .iter()
                .map(|m| {
                    Ok((
                        serde_json::to_value(m.kind)?
                            .as_str()
                            .ok_or("kind")?
                            .to_string(),
                        m.old_id.clone(),
                        m.new_id.clone(),
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            if actual != expected {
                return Err("persisted crosswalk mismatch".into());
            }
        } else {
            tx.execute(
                "INSERT INTO legacy_inputs VALUES(?1,?2,?3,?4,?5)",
                params![
                    transition.digest(),
                    transition.registry_id(),
                    transition.original_bytes(),
                    id,
                    crosswalk_digest(transition)?
                ],
            )?;
            for m in transition.mappings() {
                let k = serde_json::to_value(m.kind)?;
                tx.execute(
                    "INSERT INTO identity_crosswalk VALUES(?1,?2,?3,?4,?5)",
                    params![
                        transition.digest(),
                        transition.registry_id(),
                        word(&k)?,
                        m.old_id,
                        m.new_id
                    ],
                )?;
            }
            for (eid, sha, bytes) in artifacts {
                tx.execute(
                    "INSERT INTO legacy_artifacts VALUES(?1,?2,?3,?4)",
                    params![transition.digest(), eid, sha, bytes],
                )?;
            }
        }
        verify_legacy(&tx)?;
        tx.commit()?;
        Ok(inserted)
    }
}
impl RegistrySqliteStore {
    /// Latest envelope of `registry`, rechecked against the caller's current grant (D43).
    /// `None` when the registry does not exist yet. For the write path only.
    pub fn head_envelope(
        &self,
        registry: &str,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Option<Envelope>> {
        let tx = self.connection.unchecked_transaction()?;
        let history = validated_history(&tx)?;
        verify_legacy(&tx)?;
        let head = history
            .into_iter()
            .rev()
            .find(|(_, e)| e.registry_id == registry)
            .map(|(_, e)| e);
        if let Some(e) = &head {
            RegistryModel::record_authorized(e.clone(), access, authority)?;
        }
        tx.commit()?;
        Ok(head)
    }

    /// Compare-and-swap publish: inside the one immediate transaction, the registry head must
    /// be exactly `expected` (an `envelope_digest`, `None` = no registry yet) or nothing is
    /// written. `publish` alone only refuses snapshots that do not extend the head.
    pub fn publish_if_head(
        &mut self,
        raw: &[u8],
        expected: Option<&str>,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool> {
        let registry = serde_json::from_slice::<Envelope>(raw)?.registry_id;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let head = validated_history(&tx)?
            .into_iter()
            .rev()
            .find(|(_, e)| e.registry_id == registry)
            .map(|(_, e)| envelope_digest(&e))
            .transpose()?;
        if head.as_deref() != expected {
            return Err("stale writer: registry head moved".into());
        }
        let (_, inserted) = publish(&tx, raw, access, authority)?;
        tx.commit()?;
        Ok(inserted)
    }
}

/// A `RegistryStore` whose writes are compare-and-swap against `expected`. The trait is
/// unchanged; set `expected` to the head digest the caller built on before each use.
pub struct ExpectedHead<'a> {
    pub store: &'a mut RegistrySqliteStore,
    pub expected: Option<String>,
}
impl RegistryStore for ExpectedHead<'_> {
    fn publish(
        &mut self,
        raw: &[u8],
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool> {
        self.store
            .publish_if_head(raw, self.expected.as_deref(), access, authority)
    }
    fn restore(
        &self,
        registry: &str,
        digest: Option<&str>,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<RegistryModel> {
        self.store.restore(registry, digest, access, authority)
    }
    fn query_snapshot(&self, registry: &str) -> Result<RegistryModel> {
        self.store.query_snapshot(registry)
    }
    fn rebuild(
        &mut self,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<()> {
        self.store.rebuild(access, authority)
    }
}

impl RegistryStore for RegistrySqliteStore {
    fn publish(
        &mut self,
        raw: &[u8],
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, inserted) = publish(&tx, raw, access, authority)?;
        tx.commit()?;
        Ok(inserted)
    }
    fn restore(
        &self,
        registry: &str,
        wanted: Option<&str>,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<RegistryModel> {
        // Validate the complete chain, including hidden historical revisions. Projections
        // are not trusted query results; return only a freshly authorized model.
        let tx = self.connection.unchecked_transaction()?;
        let history = validated_history(&tx)?;
        verify_legacy(&tx)?;
        let wanted_id: Option<i64> = if let Some(d) = wanted {
            Some(tx.query_row(
                "SELECT id FROM registry_snapshots WHERE registry_id=?1 AND digest=?2",
                params![registry, d],
                |r| r.get(0),
            )?)
        } else {
            None
        };
        let e = history
            .into_iter()
            .rev()
            .find(|(id, e)| e.registry_id == registry && wanted_id.is_none_or(|v| v == *id))
            .ok_or("registry revision absent")?
            .1;
        let model = RegistryModel::record_authorized(e, access, authority)?;
        tx.commit()?;
        Ok(model)
    }

    fn query_snapshot(&self, registry: &str) -> Result<RegistryModel> {
        let tx = self.connection.unchecked_transaction()?;
        let history = validated_history(&tx)?;
        verify_legacy(&tx)?;
        let e = history
            .into_iter()
            .rev()
            .find(|(_, e)| e.registry_id == registry)
            .ok_or("registry unavailable")?
            .1;
        let model = RegistryModel::query_snapshot(e)?;
        tx.commit()?;
        Ok(model)
    }

    fn rebuild(
        &mut self,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<()> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let history = validated_history(&tx)?;
        verify_legacy(&tx)?;
        for (_, e) in &history {
            RegistryModel::record_authorized(e.clone(), access, authority)?;
        }
        for table in [
            "registry_links",
            "registry_missing",
            "registry_conflicts",
            "registry_decisions",
            "registry_claims",
            "registry_evidence",
            "registry_entities",
        ] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for (id, e) in history {
            project(&tx, id, &e)?;
        }
        tx.commit()?;
        Ok(())
    }
}
fn verify_migrations(c: &Connection, version: i64) -> Result<()> {
    let mut stmt = c.prepare("SELECT version,digest FROM migration_history ORDER BY version")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if rows.len() != version as usize
        || rows
            .iter()
            .enumerate()
            .any(|(i, (v, d))| *v != i as i64 + 1 || *d != digest(MIGRATIONS[i].as_bytes()))
    {
        return Err("migration history integrity failure".into());
    }
    Ok(())
}
fn validated_history(c: &Connection) -> Result<Vec<(i64, Envelope)>> {
    let mut stmt = c.prepare(
        "SELECT id,registry_id,digest,payload,parent_id FROM registry_snapshots ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Vec<u8>>(3)?,
            r.get::<_, Option<i64>>(4)?,
        ))
    })?;
    let mut out: Vec<(i64, Envelope)> = Vec::new();
    let mut latest: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let (id, registry, sha, raw, parent) = row?;
        let e = envelope(&raw, &sha)?;
        if registry != e.registry_id {
            return Err("snapshot registry mismatch".into());
        }
        match latest.get(&registry) {
            Some(i) => {
                if parent != Some(out[*i].0) {
                    return Err("broken snapshot lineage".into());
                }
                out[*i].1.validate_successor(&e)?;
            }
            None => {
                if parent.is_some() {
                    return Err("unexpected snapshot parent".into());
                }
            }
        }
        latest.insert(registry, out.len());
        out.push((id, e));
    }
    Ok(out)
}
fn publish(
    tx: &Transaction<'_>,
    raw: &[u8],
    access: &impl RegistryAccess,
    authority: &impl DecisionAuthority,
) -> Result<(i64, bool)> {
    let sha = digest(raw);
    let next = envelope(raw, &sha)?;
    RegistryModel::record_authorized(next.clone(), access, authority)?;
    let history = validated_history(tx)?;
    verify_legacy(tx)?;
    let existing: Option<(i64, Vec<u8>)> = tx
        .query_row(
            "SELECT id,payload FROM registry_snapshots WHERE digest=?1",
            [&sha],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, bytes)) = existing {
        if bytes != raw {
            return Err("snapshot digest collision".into());
        }
        return Ok((id, false));
    }
    let previous = history
        .iter()
        .rev()
        .find(|(_, e)| e.registry_id == next.registry_id);
    if let Some((_, old)) = previous {
        old.validate_successor(&next)?;
    }
    tx.execute(
        "INSERT INTO registry_snapshots(registry_id,digest,payload,parent_id) VALUES(?1,?2,?3,?4)",
        params![next.registry_id, sha, raw, previous.map(|(id, _)| id)],
    )?;
    let id = tx.last_insert_rowid();
    project(tx, id, &next)?;
    Ok((id, true))
}
fn verify_legacy(c: &Connection) -> Result<()> {
    let mut stmt = c.prepare(
        "SELECT digest,registry_id,payload,destination_id,crosswalk_sha256 FROM legacy_inputs",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (sha, registry, raw, destination, crosswalk_sha) = row?;
        let mut m =
            c.prepare("SELECT kind,old_id,new_id FROM identity_crosswalk WHERE digest=?1")?;
        let mappings = m
            .query_map([&sha], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .map(|v| {
                let (kind, old_id, new_id) = v?;
                Ok(portfolio_app::registry_transition::IdentityMapping {
                    snapshot_sha256: sha.clone(),
                    kind: serde_json::from_value(serde_json::Value::String(kind))?,
                    old_id,
                    new_id,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let t = V1Transition::prepare(&raw, &registry, mappings)?;
        if t.digest() != sha || crosswalk_digest(&t)? != crosswalk_sha {
            return Err("legacy snapshot integrity failure".into());
        }
        let (dest_sha, dest_raw): (String, Vec<u8>) = c.query_row(
            "SELECT digest,payload FROM registry_snapshots WHERE id=?1 AND registry_id=?2",
            params![destination, registry],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let dest = envelope(&dest_raw, &dest_sha)?;
        if t.mappings().iter().any(|m| {
            !dest
                .entities
                .iter()
                .any(|e| e.id == m.new_id && e.kind == m.kind)
        }) {
            return Err("legacy crosswalk target mismatch".into());
        }
        let old: portfolio_domain::Portfolio = serde_json::from_slice(&raw)?;
        let count: i64 = c.query_row(
            "SELECT count(*) FROM legacy_artifacts WHERE digest=?1",
            [&sha],
            |r| r.get(0),
        )?;
        if count != old.evidence.len() as i64 {
            return Err("legacy artifacts incomplete".into());
        }
        for e in old.evidence {
            let (hash, bytes): (String, Vec<u8>) = c.query_row(
                "SELECT sha256,payload FROM legacy_artifacts WHERE digest=?1 AND evidence_id=?2",
                params![sha, e.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if hash != e.sha256 || digest(&bytes) != hash {
                return Err("legacy artifact integrity failure".into());
            }
        }
    }
    Ok(())
}
fn project(tx: &Transaction<'_>, id: i64, e: &Envelope) -> Result<()> {
    for v in &e.entities {
        let kind = serde_json::to_value(v.kind)?;
        tx.execute(
            "INSERT INTO registry_entities VALUES(?1,?2,?3,?4)",
            params![id, v.id, word(&kind)?, v.label],
        )?;
    }
    for v in &e.evidence {
        let kind = serde_json::to_value(v.source.source)?;
        tx.execute(
            "INSERT INTO registry_evidence VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                id,
                v.id,
                word(&kind)?,
                v.source.scope_id,
                v.source.record_id,
                v.source.revision,
                v.source.locator,
                v.sha256,
                v.recorded_at,
                serde_json::to_string(v)?
            ],
        )?;
    }
    let link =
        |kind: &str, owner: &str, relation: &str, target_kind: &str, target: &str| -> Result<()> {
            tx.execute(
                "INSERT INTO registry_links VALUES(?1,?2,?3,?4,?5,?6)",
                params![id, kind, owner, relation, target_kind, target],
            )?;
            Ok(())
        };
    for v in &e.claims {
        let p = serde_json::to_value(v.predicate)?;
        let b = serde_json::to_value(v.basis)?;
        let s = serde_json::to_value(v.content_status)?;
        tx.execute(
            "INSERT INTO registry_claims VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                id,
                v.id,
                v.subject,
                word(&p)?,
                v.value.entity(),
                word(&b)?,
                word(&s)?,
                v.valid_from,
                v.valid_until,
                v.recorded_at,
                serde_json::to_string(v)?
            ],
        )?;
        for target in &v.evidence_ids {
            link("claim", &v.id, "evidence", "evidence", target)?;
        }
        for target in &v.derived_from {
            link("claim", &v.id, "derived_from", "claim", target)?;
        }
        for target in &v.supersedes {
            link("claim", &v.id, "supersedes", "claim", target)?;
        }
        if let Some(target) = &v.decision_id {
            link("claim", &v.id, "decision", "decision", target)?;
        }
    }
    for v in &e.decisions {
        tx.execute(
            "INSERT INTO registry_decisions VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                id,
                v.id,
                v.subject,
                v.selected,
                v.context,
                v.recorded_at,
                serde_json::to_string(v)?
            ],
        )?;
        for target in &v.authorization_evidence_ids {
            link("decision", &v.id, "authorization", "evidence", target)?;
        }
        for target in &v.supersedes {
            link("decision", &v.id, "supersedes", "decision", target)?;
        }
    }
    for v in &e.conflicts {
        tx.execute(
            "INSERT INTO registry_conflicts VALUES(?1,?2,?3,?4,?5)",
            params![
                id,
                v.id,
                v.resolution_decision_id,
                v.recorded_at,
                serde_json::to_string(v)?
            ],
        )?;
        for target in &v.claim_ids {
            link("conflict", &v.id, "alternative", "claim", target)?;
        }
        for target in &v.supersedes {
            link("conflict", &v.id, "supersedes", "conflict", target)?;
        }
        if let Some(target) = &v.resolution_decision_id {
            link("conflict", &v.id, "resolution", "decision", target)?;
        }
    }
    for (i, v) in e.missing.iter().enumerate() {
        let reason = serde_json::to_value(v.reason)?;
        tx.execute(
            "INSERT INTO registry_missing VALUES(?1,?2,?3,?4,?5)",
            params![id, i as i64, v.subject, v.dimension, word(&reason)?],
        )?;
    }
    Ok(())
}
