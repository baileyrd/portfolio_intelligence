//! Recoverable publication over the existing `RegistryStore` (#1046 increment, D51).
//!
//! publish = map, authorize, journal intent, store write, journal ack. A crash anywhere leaves a
//! journal entry that `recover` finishes idempotently. The stale-writer check is
//! check-then-publish only: it is NOT a compare-and-swap. A store adapter must provide atomic
//! compare-and-swap before any concurrency-safety claim. The journal records intent, not
//! authority: every write and replay is rechecked against current grants.
use crate::publication::{map, Input};
use crate::registry::{envelope_digest, DecisionAuthority, RegistryAccess, RegistryModel};
use crate::registry_store::RegistryStore;
use portfolio_domain::registry::Envelope;
use portfolio_domain::Result;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Intent,
    Published,
    Acked,
    /// Refused or stale; the store was not changed by this intent.
    Aborted,
}

/// Exact bytes to publish, plus the head they were built on (`None` = no registry yet).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Intent {
    pub registry_id: String,
    pub base: Option<String>,
    pub digest: String,
    pub raw: Vec<u8>,
}

pub trait PublicationJournal {
    /// The latest intent that is neither acked nor aborted.
    fn pending(&self, registry_id: &str) -> Result<Option<(Intent, State)>>;
    fn record(&mut self, intent: Intent) -> Result<()>;
    fn advance(&mut self, registry_id: &str, digest: &str, state: State) -> Result<()>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// `previous` already held everything: nothing journalled or written.
    Unchanged,
    Published,
    /// A pending intent was completed.
    Recovered,
    /// Nothing pending.
    Idle,
}

pub struct Coordinator<S, J> {
    pub store: S,
    pub journal: J,
}

impl<S: RegistryStore, J: PublicationJournal> Coordinator<S, J> {
    pub fn new(store: S, journal: J) -> Self {
        Self { store, journal }
    }

    /// `previous` must be the head the caller built on. A moved head is refused with no write.
    pub fn publish(
        &mut self,
        previous: Option<&Envelope>,
        input: &Input,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Outcome> {
        let id = input.registry_id;
        if self.journal.pending(id)?.is_some() {
            return Err("pending publication: recover first".into());
        }
        let base = previous.map(envelope_digest).transpose()?;
        if self.head(id) != base {
            return Err("stale writer: registry head moved".into());
        }
        let p = map(previous, input)?;
        if !p.changed {
            return Ok(Outcome::Unchanged);
        }
        // Never journal evidence the current grant cannot read.
        RegistryModel::record_authorized(p.envelope.clone(), access, authority)?;
        let raw = serde_json::to_vec(&p.envelope)?;
        let intent = Intent {
            registry_id: id.into(),
            base,
            digest: format!("{:x}", Sha256::digest(&raw)),
            raw,
        };
        self.journal.record(intent.clone())?;
        self.finish(&intent, State::Intent, true, access, authority)?;
        Ok(Outcome::Published)
    }

    /// Finish the pending intent for `registry_id`. A transient failure keeps it pending.
    pub fn recover(
        &mut self,
        registry_id: &str,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Outcome> {
        let Some((intent, state)) = self.journal.pending(registry_id)? else {
            return Ok(Outcome::Idle);
        };
        self.finish(&intent, state, false, access, authority)?;
        Ok(Outcome::Recovered)
    }

    fn finish(
        &mut self,
        intent: &Intent,
        state: State,
        fresh: bool,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<()> {
        let (id, digest) = (intent.registry_id.as_str(), intent.digest.as_str());
        if state == State::Intent && self.head(id).as_deref() != Some(digest) {
            if self.head(id) != intent.base {
                self.journal.advance(id, digest, State::Aborted)?;
                return Err("stale writer: registry head moved".into());
            }
            if let Err(e) = self.store.publish(&intent.raw, access, authority) {
                // The write may have landed before the error: the head is the only truth.
                if self.head(id).as_deref() != Some(digest) {
                    if fresh {
                        self.journal.advance(id, digest, State::Aborted)?;
                    }
                    return Err(e);
                }
            }
        }
        if state != State::Published {
            self.journal.advance(id, digest, State::Published)?;
        }
        self.journal.advance(id, digest, State::Acked)
    }

    /// Current head, or `None` when absent or unreadable. The store's own successor validation
    /// stays the backstop for the unreadable case.
    fn head(&self, registry_id: &str) -> Option<String> {
        self.store.query_snapshot(registry_id).ok()?.digest().ok()
    }
}
