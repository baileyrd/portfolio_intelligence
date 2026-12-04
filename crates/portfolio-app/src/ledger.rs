//! Ledger seam: capability status through the existing source contract (#1035, M4.3).
use portfolio_domain::ledger::{disabled, LedgerStatus};
use portfolio_domain::source::{
    SourceCapabilities, SourceCapability, SourceReadError, SourceScope,
};
use std::num::NonZeroU16;

/// Advertises what a Ledger adapter supports. The only implementation today is [`DisabledLedger`].
pub trait LedgerPort {
    fn capabilities(&self, scope: &SourceScope) -> Result<SourceCapabilities, SourceReadError>;
}

/// No supported Ledger contract exists: always `UnsupportedSource`, never a guessed read.
pub struct DisabledLedger;

impl LedgerPort for DisabledLedger {
    fn capabilities(&self, _: &SourceScope) -> Result<SourceCapabilities, SourceReadError> {
        Err(SourceReadError::UnsupportedSource)
    }
}

/// Map negotiation to a status. Unsupported, unavailable and mismatch stay distinct.
pub fn ledger_status(port: &impl LedgerPort, scope: &SourceScope) -> LedgerStatus {
    let caps = match port.capabilities(scope) {
        Ok(c) => c,
        Err(SourceReadError::UnsupportedSource) => return disabled(),
        Err(SourceReadError::Unauthorized) => return LedgerStatus::Denied,
        Err(_) => return LedgerStatus::Unavailable,
    };
    let required = [
        SourceCapability::ListReferences,
        SourceCapability::RevisionIdentifiers,
    ];
    match caps.negotiate(scope, &[NonZeroU16::MIN], &required) {
        Ok(c) => LedgerStatus::Available {
            major: c.major.get(),
        },
        Err(SourceReadError::UnsupportedVersion) => LedgerStatus::VersionMismatch {
            offered: caps.versions.iter().map(|v| v.major.get()).collect(),
        },
        Err(SourceReadError::Unauthorized) => LedgerStatus::Denied,
        Err(_) => LedgerStatus::Unavailable,
    }
}
