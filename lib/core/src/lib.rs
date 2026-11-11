//! # probl-lib-core — what a problem is, for the whole fleet.
//!
//! The problem substrate (ao-ao/docs/md/problem-substrate.md), built from
//! the observability side: a state change of something watched opens or
//! closes a [`Problem`]; a problem has a [`Severity`], may be acknowledged,
//! suppressed (a [`MaintenanceWindow`], or a failed upstream asset — the
//! [`AssetRow`]'s `depends_on`) and grouped with others.
//!
//! The vocabulary came from moni (moni-lib-core) on 2026-11-11, unchanged:
//! moni measures and says the state ([`HealthState`], a [`Transition`]
//! between two), probl keeps what is wrong. moni re-exports these types.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

impl Default for Severity {
    fn default() -> Self {
        Severity::Warning
    }
}

/// The health state a trigger holds for its asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthState {
    Ok,
    Problem,
    /// The check could not produce a value (transport failure) —
    /// distinct from a threshold breach.
    Unknown,
}

/// One row of the state-transition LEDGER — the compact live
/// artifact availability/SLA arithmetic runs on, and the part of
/// live data that ALWAYS archives into lens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transition {
    pub trigger_id: String,
    pub asset: String,
    pub from: HealthState,
    pub to: HealthState,
    pub at: chrono::DateTime<chrono::Utc>,
    pub severity: Severity,
}

/// A problem: an open PROBLEM state with its escalation lifecycle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Problem {
    pub trigger_id: String,
    pub asset: String,
    pub severity: Severity,
    pub opened_at: chrono::DateTime<chrono::Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Why this problem is quiet: `maintenance:<window>` or
    /// `topology:<upstream identity>` (root-cause suppression). A
    /// suppressed problem exists and resolves normally — it never
    /// escalates or pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppressed: Option<String>,
    /// The correlated event this problem belongs to (msgh's correlator,
    /// rules per family): problems of the same key in a sliding window,
    /// and the problems of assets depending on a failed asset, share one
    /// group id. Absent when no correlation ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// One asset from the register EXPORT — the loose coupling to
/// discovery: moni reads a JSON export (aoex disc/amsm emit), it
/// does not link the register crates. `depends_on` carries upstream
/// identities from the asset graph's edges (ConnectedTo/RunsOn) —
/// the raw material for topology-aware root-cause suppression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetRow {
    pub identity: String,
    pub kind: String,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// A maintenance window (the Zabbix lesson): problems opened for
/// matching assets while the window is active are SUPPRESSED — state
/// is still tracked (the ledger stays honest), nobody is paged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceWindow {
    pub id: String,
    /// Asset selector: identity prefix match.
    pub asset_prefix: String,
    pub from: chrono::DateTime<chrono::Utc>,
    pub to: chrono::DateTime<chrono::Utc>,
}

impl MaintenanceWindow {
    pub fn active_for(&self, asset: &str, at: chrono::DateTime<chrono::Utc>) -> bool {
        asset.starts_with(&self.asset_prefix) && at >= self.from && at < self.to
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_is_the_default_severity() {
        assert_eq!(Severity::default(), Severity::Warning);
    }

    #[test]
    fn maintenance_window_boundaries_are_exact() {
        let w = MaintenanceWindow {
            id: "w".into(),
            asset_prefix: "stor#".into(),
            from: "2026-08-15T00:00:00Z".parse().unwrap(),
            to: "2026-08-15T02:00:00Z".parse().unwrap(),
        };
        let ts = |s: &str| s.parse().unwrap();
        assert!(w.active_for("stor#fas1", ts("2026-08-15T00:00:00Z")), "from is inclusive");
        assert!(w.active_for("stor#fas1", ts("2026-08-15T01:59:59Z")));
        assert!(!w.active_for("stor#fas1", ts("2026-08-15T02:00:00Z")), "to is exclusive");
        assert!(!w.active_for("stor#fas1", ts("2026-08-14T23:59:59Z")), "before from");
        assert!(!w.active_for("net#sw1", ts("2026-08-15T01:00:00Z")), "prefix gates");
    }

    #[test]
    fn severity_orders_info_warning_critical() {
        assert!(Severity::Info < Severity::Warning);
        assert!(Severity::Warning < Severity::Critical);
    }
}
