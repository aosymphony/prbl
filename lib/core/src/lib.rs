//! # prbl-lib-core — what a problem is, for the whole fleet.
//!
//! The problem substrate (ao-ao/docs/md/problem-substrate.md), built from
//! the observability side: a state change of something watched opens or
//! closes a [`Problem`]; a problem has a [`Severity`], may be acknowledged,
//! suppressed (a [`MaintenanceWindow`], or a failed upstream asset — the
//! [`AssetRow`]'s `depends_on`) and grouped with others.
//!
//! The vocabulary came from moni (moni-lib-core) on 2026-11-11, unchanged:
//! moni measures and says the state ([`HealthState`], a [`Transition`]
//! between two), prbl keeps what is wrong. moni re-exports these types.
//!
//! The problem's own fold is here too: [`apply_transition`] opens and
//! resolves it, [`acknowledge`] acknowledges it. What is done about an open
//! problem — escalation, suppression, grouping — is prbl-lib-escalate's.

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
/// live data that ALWAYS archives into obsv.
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

// ── THE PROBLEM'S OWN FOLD ──────────────────────────────────────────────
// A problem opens and closes with the state of what is watched, and is
// acknowledged by a person: the problem itself, in every edition. What is
// done ABOUT an open problem — time-based escalation, maintenance and
// topology suppression, grouping — is prbl-lib-escalate's.

/// Fold a transition into the open-problem set.
/// Into `Problem` → open (idempotent per trigger+asset); out of
/// `Problem` → resolve any open problem.
pub fn apply_transition(open: &mut Vec<Problem>, tr: &Transition) {
    let key = |p: &Problem| p.trigger_id == tr.trigger_id && p.asset == tr.asset && p.resolved_at.is_none();
    match tr.to {
        HealthState::Problem => {
            if !open.iter().any(key) {
                open.push(Problem {
                    trigger_id: tr.trigger_id.clone(),
                    asset: tr.asset.clone(),
                    severity: tr.severity,
                    opened_at: tr.at,
                    acknowledged_at: None,
                    resolved_at: None,
                    suppressed: None,
                    group: None,
                });
            }
        }
        HealthState::Ok | HealthState::Unknown => {
            if let Some(p) = open.iter_mut().find(|p| key(p)) {
                p.resolved_at = Some(tr.at);
            }
        }
    }
}

/// Acknowledge an open problem. Returns false when nothing matched.
pub fn acknowledge(open: &mut [Problem], trigger_id: &str, asset: &str, at: chrono::DateTime<chrono::Utc>) -> bool {
    match open
        .iter_mut()
        .find(|p| p.trigger_id == trigger_id && p.asset == asset && p.resolved_at.is_none())
    {
        Some(p) if p.acknowledged_at.is_none() => {
            p.acknowledged_at = Some(at);
            true
        }
        _ => false,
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

    fn tr(at: &str, to: HealthState) -> Transition {
        Transition {
            trigger_id: "t1".into(),
            asset: "a1".into(),
            from: HealthState::Ok,
            to,
            at: at.parse().unwrap(),
            severity: Severity::Critical,
        }
    }

    fn ts(s: &str) -> chrono::DateTime<chrono::Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn open_is_idempotent_and_resolve_closes() {
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:00:00Z", HealthState::Problem));
        apply_transition(&mut open, &tr("2026-08-15T00:01:00Z", HealthState::Problem));
        assert_eq!(open.len(), 1, "re-opening the same problem must not duplicate");
        apply_transition(&mut open, &tr("2026-08-15T00:10:00Z", HealthState::Ok));
        assert_eq!(open[0].resolved_at, Some(ts("2026-08-15T00:10:00Z")));
    }

    #[test]
    fn ack_only_hits_the_open_problem_once() {
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:00:00Z", HealthState::Problem));
        assert!(acknowledge(&mut open, "t1", "a1", ts("2026-08-15T00:05:00Z")));
        assert!(!acknowledge(&mut open, "t1", "a1", ts("2026-08-15T00:06:00Z")), "double ack");
        assert!(!acknowledge(&mut open, "tX", "a1", ts("2026-08-15T00:05:00Z")), "wrong trigger");
    }

    #[test]
    fn ack_guards_are_conjunctive_and_resolved_blocks_ack() {
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:00:00Z", HealthState::Problem));
        // wrong ASSET with the right trigger must NOT ack
        assert!(!acknowledge(&mut open, "t1", "aX", ts("2026-08-15T00:05:00Z")));
        // resolve, then ack must fail
        apply_transition(&mut open, &tr("2026-08-15T00:06:00Z", HealthState::Ok));
        assert!(!acknowledge(&mut open, "t1", "a1", ts("2026-08-15T00:07:00Z")));
    }
}
