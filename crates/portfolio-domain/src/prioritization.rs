//! Prioritization factor and uncertainty contract (#1042 / M6.1).
//!
//! Types and validation only. An [`Assessment`] never carries a Mill Board priority, and nothing
//! here can write one: ranking is advice, the board stays authoritative (D9). Every factor must be
//! stated explicitly, either with a value and its provenance or as `unknown`. There are no default
//! measurements: an absent factor rejects, and an unknown one stays unknown (never zero).
//! Weights and ceilings come from owner configuration; none is built in.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Version of this contract's JSON shape.
pub const SCHEMA_VERSION: u32 = 1;
/// Upper bound of every [`Unit::Score`] value and of normalized values.
pub const SCALE: u32 = 100;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Factor {
    StrategicValue,
    Reuse,
    Maturity,
    RemainingEffort,
    TechnicalRisk,
    Dependencies,
    DuplicationReduction,
    OpportunityCost,
    OwnerPreference,
    EvidenceConfidence,
}

impl Factor {
    pub const ALL: [Factor; 10] = [
        Factor::StrategicValue,
        Factor::Reuse,
        Factor::Maturity,
        Factor::RemainingEffort,
        Factor::TechnicalRisk,
        Factor::Dependencies,
        Factor::DuplicationReduction,
        Factor::OpportunityCost,
        Factor::OwnerPreference,
        Factor::EvidenceConfidence,
    ];

    pub fn unit(self) -> Unit {
        match self {
            Factor::RemainingEffort => Unit::PersonDays,
            Factor::Dependencies => Unit::Count,
            _ => Unit::Score,
        }
    }

    /// Whether a larger raw value helps (`Benefit`) or hurts (`Cost`) the subject's priority.
    pub fn direction(self) -> Direction {
        match self {
            Factor::RemainingEffort
            | Factor::TechnicalRisk
            | Factor::Dependencies
            | Factor::OpportunityCost => Direction::Cost,
            _ => Direction::Benefit,
        }
    }
}

/// Unit of a raw factor value. Whole numbers only, so results are exact and reproducible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit {
    /// 0..=100, an ordinal judgement on the factor's own scale.
    Score,
    /// Whole remaining person-days.
    PersonDays,
    /// Number of unresolved prerequisites.
    Count,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Benefit,
    Cost,
}

/// Where a known value came from. The kinds are never merged: scoring must label them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Provenance {
    /// Taken from cited evidence.
    Measured { evidence_ids: Vec<String> },
    /// Stated by a named owner. A judgement, not a measurement.
    OwnerEstimate { owner: String, recorded_at: String },
    /// Derived by a versioned analyzer from other evidence.
    Inferred {
        analyzer: String,
        evidence_ids: Vec<String>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Estimate {
    Known {
        value: u32,
        provenance: Provenance,
    },
    /// Explicitly not known. `reason` says what evidence is missing.
    Unknown {
        reason: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PriorityError {
    MissingFactor(Factor),
    DuplicateFactor(Factor),
    OutOfRange {
        factor: Factor,
        value: u32,
        max: u32,
    },
    MissingProvenance(Factor),
    EmptyField(&'static str),
    MissingWeight(Factor),
    ZeroWeights,
    WeightTooLarge(Factor),
    ZeroCeiling(&'static str),
    UnsupportedSchema(u32),
}

impl fmt::Display for PriorityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use PriorityError::*;
        match self {
            MissingFactor(x) => write!(f, "factor {x:?} is not stated; use unknown with a reason"),
            DuplicateFactor(x) => write!(f, "factor {x:?} is stated twice"),
            OutOfRange { factor, value, max } => {
                write!(f, "factor {factor:?} value {value} exceeds {max}")
            }
            MissingProvenance(x) => write!(f, "factor {x:?} needs evidence ids, owner or analyzer"),
            EmptyField(name) => write!(f, "{name} must not be empty"),
            MissingWeight(x) => write!(f, "no weight for factor {x:?}; use 0 to ignore it"),
            ZeroWeights => write!(f, "weights must not all be zero"),
            WeightTooLarge(x) => write!(f, "weight for factor {x:?} exceeds {SCALE}"),
            ZeroCeiling(name) => write!(f, "{name} must be greater than zero"),
            UnsupportedSchema(v) => write!(f, "unsupported schema_version {v}"),
        }
    }
}

impl std::error::Error for PriorityError {}

fn non_empty(name: &'static str, s: &str) -> Result<(), PriorityError> {
    if s.trim().is_empty() {
        return Err(PriorityError::EmptyField(name));
    }
    Ok(())
}

fn cited(factor: Factor, ids: &[String]) -> Result<(), PriorityError> {
    if ids.is_empty() || ids.iter().any(|i| i.trim().is_empty()) {
        return Err(PriorityError::MissingProvenance(factor));
    }
    Ok(())
}

impl Provenance {
    fn validate(&self, factor: Factor) -> Result<(), PriorityError> {
        match self {
            Provenance::Measured { evidence_ids } => cited(factor, evidence_ids),
            Provenance::OwnerEstimate { owner, recorded_at } => {
                non_empty("owner", owner)?;
                non_empty("recorded_at", recorded_at)
            }
            Provenance::Inferred {
                analyzer,
                evidence_ids,
            } => {
                non_empty("analyzer", analyzer)?;
                cited(factor, evidence_ids)
            }
        }
    }
}

impl Estimate {
    fn validate(&self, factor: Factor) -> Result<(), PriorityError> {
        match self {
            Estimate::Unknown { reason } => non_empty("reason", reason),
            Estimate::Known { value, provenance } => {
                if factor.unit() == Unit::Score && *value > SCALE {
                    return Err(PriorityError::OutOfRange {
                        factor,
                        value: *value,
                        max: SCALE,
                    });
                }
                provenance.validate(factor)
            }
        }
    }
}

/// One subject's (project's or portfolio's) factors. Holds no Mill Board priority by construction;
/// unknown JSON fields are rejected, so one cannot be smuggled in.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "RawAssessment", into = "RawAssessment")]
pub struct Assessment {
    subject: String,
    estimates: BTreeMap<Factor, Estimate>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RawAssessment {
    schema_version: u32,
    subject: String,
    estimates: Vec<(Factor, Estimate)>,
}

impl Assessment {
    /// Every [`Factor`] must appear exactly once, known with provenance or explicitly unknown.
    pub fn new(
        subject: impl Into<String>,
        estimates: impl IntoIterator<Item = (Factor, Estimate)>,
    ) -> Result<Self, PriorityError> {
        let subject = subject.into();
        non_empty("subject", &subject)?;
        let mut map = BTreeMap::new();
        for (factor, estimate) in estimates {
            estimate.validate(factor)?;
            if map.insert(factor, estimate).is_some() {
                return Err(PriorityError::DuplicateFactor(factor));
            }
        }
        if let Some(missing) = Factor::ALL.into_iter().find(|f| !map.contains_key(f)) {
            return Err(PriorityError::MissingFactor(missing));
        }
        Ok(Self {
            subject,
            estimates: map,
        })
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }

    pub fn estimate(&self, factor: Factor) -> &Estimate {
        &self.estimates[&factor]
    }
}

impl TryFrom<RawAssessment> for Assessment {
    type Error = PriorityError;
    fn try_from(raw: RawAssessment) -> Result<Self, Self::Error> {
        if raw.schema_version != SCHEMA_VERSION {
            return Err(PriorityError::UnsupportedSchema(raw.schema_version));
        }
        Assessment::new(raw.subject, raw.estimates)
    }
}

impl From<Assessment> for RawAssessment {
    fn from(a: Assessment) -> Self {
        RawAssessment {
            schema_version: SCHEMA_VERSION,
            subject: a.subject,
            estimates: a.estimates.into_iter().collect(),
        }
    }
}

/// Owner-supplied weights and normalization ceilings. There are no defaults.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "RawConfig", into = "RawConfig")]
pub struct PriorityConfig {
    weights: BTreeMap<Factor, u32>,
    effort_ceiling_days: u32,
    dependency_ceiling: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    schema_version: u32,
    weights: Vec<(Factor, u32)>,
    effort_ceiling_days: u32,
    dependency_ceiling: u32,
}

impl PriorityConfig {
    /// Every factor needs a weight in `0..=100` (0 ignores it) and at least one must be positive.
    /// Raw values at or above a ceiling normalize as the worst case.
    pub fn new(
        weights: impl IntoIterator<Item = (Factor, u32)>,
        effort_ceiling_days: u32,
        dependency_ceiling: u32,
    ) -> Result<Self, PriorityError> {
        if effort_ceiling_days == 0 {
            return Err(PriorityError::ZeroCeiling("effort_ceiling_days"));
        }
        if dependency_ceiling == 0 {
            return Err(PriorityError::ZeroCeiling("dependency_ceiling"));
        }
        let mut map = BTreeMap::new();
        for (factor, weight) in weights {
            if weight > SCALE {
                return Err(PriorityError::WeightTooLarge(factor));
            }
            if map.insert(factor, weight).is_some() {
                return Err(PriorityError::DuplicateFactor(factor));
            }
        }
        if let Some(missing) = Factor::ALL.into_iter().find(|f| !map.contains_key(f)) {
            return Err(PriorityError::MissingWeight(missing));
        }
        if map.values().all(|w| *w == 0) {
            return Err(PriorityError::ZeroWeights);
        }
        Ok(Self {
            weights: map,
            effort_ceiling_days,
            dependency_ceiling,
        })
    }

    pub fn effort_ceiling_days(&self) -> u32 {
        self.effort_ceiling_days
    }

    pub fn dependency_ceiling(&self) -> u32 {
        self.dependency_ceiling
    }

    pub fn weight(&self, factor: Factor) -> u32 {
        self.weights[&factor]
    }

    /// Map a raw value onto `0..=100` where higher always means a higher priority, so cost factors
    /// are inverted. Exact integer arithmetic (rounds down). Callers pass only validated values.
    pub fn normalize(&self, factor: Factor, value: u32) -> u32 {
        let scaled = match factor.unit() {
            Unit::Score => value.min(SCALE),
            Unit::PersonDays => ratio(value, self.effort_ceiling_days),
            Unit::Count => ratio(value, self.dependency_ceiling),
        };
        match factor.direction() {
            Direction::Benefit => scaled,
            Direction::Cost => SCALE - scaled,
        }
    }
}

fn ratio(value: u32, ceiling: u32) -> u32 {
    (u64::from(value.min(ceiling)) * u64::from(SCALE) / u64::from(ceiling)) as u32
}

impl TryFrom<RawConfig> for PriorityConfig {
    type Error = PriorityError;
    fn try_from(raw: RawConfig) -> Result<Self, Self::Error> {
        if raw.schema_version != SCHEMA_VERSION {
            return Err(PriorityError::UnsupportedSchema(raw.schema_version));
        }
        PriorityConfig::new(raw.weights, raw.effort_ceiling_days, raw.dependency_ceiling)
    }
}

impl From<PriorityConfig> for RawConfig {
    fn from(c: PriorityConfig) -> Self {
        RawConfig {
            schema_version: SCHEMA_VERSION,
            weights: c.weights.into_iter().collect(),
            effort_ceiling_days: c.effort_ceiling_days,
            dependency_ceiling: c.dependency_ceiling,
        }
    }
}
