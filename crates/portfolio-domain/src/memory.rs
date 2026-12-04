//! Read-only memory records and citations from a RemindMe-like service (#1034, M4.2).
//!
//! The service stays authoritative: records are copies with source identity, never a replica of its
//! private store. Retrieved text is untrusted evidence (D11). Sensitive or secret-looking content is
//! redacted here, before it can reach any caller.
use crate::source::SourceScope;
use serde::{Deserialize, Serialize};

pub const REDACTED: &str = "[redacted]";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryState {
    Active,
    /// `valid_until` has passed at the time of retrieval.
    Expired,
    Dormant,
    Superseded,
    /// Active, but another active record claims a different object for the same subject and predicate.
    Conflicting,
    /// The service reported a status this build does not know; never treated as active.
    Unknown,
}

/// Who wrote it: the authority behind the text, kept distinct (observed/inferred/approved, D10).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Writer {
    Human,
    Model,
    Hook,
    Importer,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryRecord {
    /// Opaque, scoped to the service scope.
    pub id: String,
    pub kind: String,
    /// `None` when redacted (sensitive memory).
    pub content: Option<String>,
    pub redacted: bool,
    pub state: MemoryState,
    pub writer: Writer,
    pub confidence: Option<f64>,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    /// Service-side last update; the record's revision identity.
    pub updated_at: Option<String>,
    pub subject: Option<String>,
    pub predicate: Option<String>,
    pub object: Option<String>,
    pub superseded_by: Option<String>,
    /// Identity of the source document or capture the memory came from, if the service names one.
    pub source_ref: Option<String>,
}

/// What a read of the original source found.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum OriginalStatus {
    /// The record names no original; nothing to verify.
    NoSource,
    Found {
        sha256: String,
    },
    Missing,
    Unavailable,
}

/// Cites one record with the authority it carries; never a claim that the content is true.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    pub scope: SourceScope,
    pub memory_id: String,
    pub revision: Option<String>,
    pub writer: Writer,
    pub state: MemoryState,
    pub original: OriginalStatus,
}

/// Replace likely credentials. Conservative: a token is redacted if it has a known secret prefix.
pub fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_key_block = false;
    for line in text.lines() {
        if line.contains("-----BEGIN") {
            in_key_block = true;
        }
        if in_key_block {
            if line.contains("-----END") {
                in_key_block = false;
            }
            out.push_str(REDACTED);
            out.push('\n');
            continue;
        }
        out.push_str(&scrub_line(line));
        out.push('\n');
    }
    out.trim_end_matches('\n').to_string()
}

/// Redact every token (a run of `[A-Za-z0-9_.-]`) that starts with a known secret prefix, wherever
/// it sits: after `=`, `:`, tabs, quotes or brackets. Separators are kept verbatim.
fn scrub_line(line: &str) -> String {
    const PREFIXES: [&str; 17] = [
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "sk-",
        "sk_live_",
        "rk_live_",
        "xox",
        "xapp-",
        "AKIA",
        "ASIA",
        "AIza",
        "eyJ",
        "npm_",
    ];
    let is_tok = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while !rest.is_empty() {
        let split = rest.find(|c| is_tok(c) != is_tok(rest.chars().next().unwrap_or(' ')));
        let (run, tail) = rest.split_at(split.unwrap_or(rest.len()));
        // Leading punctuation (`...ghp_x`, `-sk-x`) never hides a token; it is kept verbatim.
        let (lead, body) = run.split_at(
            run.len()
                - run
                    .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                    .len(),
        );
        let secret = body.len() >= 12 && PREFIXES.iter().any(|p| body.starts_with(p));
        out.push_str(lead);
        out.push_str(if secret { REDACTED } else { body });
        rest = tail;
    }
    out
}

/// Seconds since the Unix epoch for an RFC 3339 timestamp; `None` when it does not parse.
pub fn epoch_seconds(ts: &str) -> Option<i64> {
    let b = ts.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't') {
        return None;
    }
    let n = |r: std::ops::Range<usize>| ts.get(r)?.parse::<i64>().ok();
    let (y, m, d, h, mi, s) = (
        n(0..4)?,
        n(5..7)?,
        n(8..10)?,
        n(11..13)?,
        n(14..16)?,
        n(17..19)?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut rest = &ts[19..];
    if rest.starts_with('.') {
        rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    }
    let offset = match rest {
        "Z" | "z" => 0,
        o if o.len() == 6 && (o.starts_with('+') || o.starts_with('-')) => {
            let v =
                o.get(1..3)?.parse::<i64>().ok()? * 3600 + o.get(4..6)?.parse::<i64>().ok()? * 60;
            if o.starts_with('-') {
                -v
            } else {
                v
            }
        }
        _ => return None,
    };
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s - offset)
}

/// `(subject, predicate, object, is_active)` of one record.
type Triple = (Option<String>, Option<String>, Option<String>, bool);

/// Mark active records that disagree on the same subject and predicate. Pure and order independent.
pub fn mark_conflicts(records: &mut [MemoryRecord]) {
    let snapshot: Vec<Triple> = records
        .iter()
        .map(|r| {
            (
                r.subject.clone(),
                r.predicate.clone(),
                r.object.clone(),
                r.state == MemoryState::Active,
            )
        })
        .collect();
    for (i, r) in records.iter_mut().enumerate() {
        let (Some(s), Some(p), Some(o), true) = &snapshot[i] else {
            continue;
        };
        let clash = snapshot.iter().enumerate().any(|(j, other)| {
            j != i
                && other.3
                && other.0.as_ref() == Some(s)
                && other.1.as_ref() == Some(p)
                && other.2.as_ref().is_some_and(|x| x != o)
        });
        if clash {
            r.state = MemoryState::Conflicting;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_covers_more_token_families() {
        for t in [
            "ghu_abcdefghijklmnop1234",
            "glpat-abcdefghijklmnop12",
            "sk_live_abcdefghijklmnop12",
            "ASIAabcdefghijklmnop12",
            "AIzaabcdefghijklmnop1234",
            "xapp-1-abcdefghijklmnop",
        ] {
            assert_eq!(scrub(&format!("k={t}")), "k=[redacted]", "{t}");
        }
    }

    #[test]
    fn scrub_redacts_tokens_and_key_blocks_only() {
        let t = "use ghp_abcdefghijklmnop1234 now\n-----BEGIN KEY-----\nxx\n-----END KEY-----\nplain sk-short";
        let s = scrub(t);
        assert_eq!(
            s,
            "use [redacted] now\n[redacted]\n[redacted]\n[redacted]\nplain sk-short"
        );
    }

    #[test]
    fn scrub_finds_tokens_after_assignments_tabs_and_quotes() {
        for t in [
            "token=ghp_abcdefghijklmnop1234",
            "token\tghp_abcdefghijklmnop1234",
            "{\"k\":\"ghp_abcdefghijklmnop1234\"}",
            "(sk-abcdefghijklmnop)",
            "...ghp_abcdefghijklmnop1234",
            "x --ghp_abcdefghijklmnop1234",
        ] {
            let s = scrub(t);
            assert!(
                s.contains("[redacted]") && !s.contains("abcdefghijklmnop"),
                "{s}"
            );
        }
        assert_eq!(scrub("a=b:c\td"), "a=b:c\td");
    }

    #[test]
    fn epoch_parses_offsets_and_rejects_garbage() {
        assert_eq!(epoch_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            epoch_seconds("2023-11-14T22:13:20+00:00"),
            Some(1_700_000_000)
        );
        assert_eq!(
            epoch_seconds("2023-11-14T23:13:20.123456789+01:00"),
            Some(1_700_000_000)
        );
        assert_eq!(epoch_seconds("tomorrow"), None);
        assert_eq!(epoch_seconds("2023-13-14T22:13:20Z"), None);
    }
}
