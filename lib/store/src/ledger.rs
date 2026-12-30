//! THE LEDGER — every change of every occurrence of one source and scope,
//! with who and when, in one append-only file (`ledger.jsonl`).
//!
//! - an entry is one line, appended and synced; a line that is not one is
//!   skipped on reading, the rest stays readable;
//! - the kinds: `opened`, `resolved` (the transitions), `worsened` (an open
//!   one raised again with a higher severity), `acknowledged`,
//!   `noted`, `suppressed`, `grouped`, `attributed`, `evidence`;
//! - [`replay`] folds the transitions of the ledger into the occurrences: a
//!   replay of the ledger equals what the store keeps;
//! - [`read`] filters by key and time, for `show ledger`.

use std::fs::{self, OpenOptions};
use std::io::Write;

use chrono::{DateTime, Utc};
use prbl_lib_core::{apply_transition, HealthState, Problem, Severity, Transition};
use serde::{Deserialize, Serialize};

use crate::ProblemStore;

const LEDGER: &str = "ledger.jsonl";

/// What one entry of the ledger records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Opened,
    Resolved,
    Worsened,
    Acknowledged,
    Noted,
    Suppressed,
    Grouped,
    Attributed,
    Evidence,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Opened => "opened",
            Kind::Resolved => "resolved",
            Kind::Worsened => "worsened",
            Kind::Acknowledged => "acknowledged",
            Kind::Noted => "noted",
            Kind::Suppressed => "suppressed",
            Kind::Grouped => "grouped",
            Kind::Attributed => "attributed",
            Kind::Evidence => "evidence",
        }
    }
}

/// One entry: what happened to the occurrence of `trigger` on `asset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub at: DateTime<Utc>,
    pub kind: Kind,
    pub trigger: String,
    pub asset: String,
    /// who: a person, or the source that raised it (`moni`, `wfen`, …)
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    /// the note, the suppression reason, the group, the problem, the file
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Entry {
    /// The entry a transition writes: into PROBLEM = opened, out = resolved.
    pub fn of(tr: &Transition, by: &str) -> Self {
        Self {
            at: tr.at,
            kind: if tr.to == HealthState::Problem { Kind::Opened } else { Kind::Resolved },
            trigger: tr.trigger_id.clone(),
            asset: tr.asset.clone(),
            by: by.to_string(),
            severity: Some(tr.severity),
            text: String::new(),
        }
    }
}

/// What `read` keeps: a key (trigger, asset; empty = any) and a time.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub trigger: String,
    pub asset: String,
    pub since: Option<DateTime<Utc>>,
}

impl ProblemStore {
    /// Append an entry; durable when this returns.
    pub fn record(&self, e: &Entry) -> Result<(), String> {
        fs::create_dir_all(self.dir()).map_err(|x| format!("{}: {x}", self.dir().display()))?;
        let p = self.dir().join(LEDGER);
        let line = serde_json::to_string(e).map_err(|x| x.to_string())?;
        let mut f = OpenOptions::new().create(true).append(true).open(&p).map_err(|x| format!("{}: {x}", p.display()))?;
        f.write_all(format!("{line}\n").as_bytes()).and_then(|_| f.sync_all()).map_err(|x| format!("{}: {x}", p.display()))
    }

    /// Every entry, oldest first; a line that is not one is skipped.
    pub fn ledger(&self) -> Vec<Entry> {
        fs::read_to_string(self.dir().join(LEDGER)).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
    }

    /// The entries the filter keeps.
    pub fn read(&self, f: &Filter) -> Vec<Entry> {
        self.ledger()
            .into_iter()
            .filter(|e| (f.trigger.is_empty() || e.trigger == f.trigger) && (f.asset.is_empty() || e.asset == f.asset) && f.since.is_none_or(|s| e.at >= s))
            .collect()
    }
}

/// THE OCCURRENCES the transitions of a ledger make, in order: what the
/// store keeps, rebuilt.
pub fn replay(entries: &[Entry]) -> Vec<Problem> {
    let mut out = Vec::new();
    for e in entries {
        let to = match e.kind {
            Kind::Opened => HealthState::Problem,
            Kind::Resolved => HealthState::Ok,
            Kind::Worsened => {
                if let (Some(p), Some(s)) = (out.iter_mut().rev().find(|p: &&mut Problem| p.trigger_id == e.trigger && p.asset == e.asset && p.resolved_at.is_none()), e.severity) {
                    p.severity = p.severity.max(s);
                }
                continue;
            }
            _ => continue,
        };
        let tr = Transition { trigger_id: e.trigger.clone(), asset: e.asset.clone(), from: HealthState::Ok, to, at: e.at, severity: e.severity.unwrap_or_default() };
        apply_transition(&mut out, &tr);
    }
    for e in entries.iter().filter(|e| e.kind == Kind::Acknowledged) {
        if let Some(p) = out.iter_mut().find(|p| p.trigger_id == e.trigger && p.asset == e.asset && p.opened_at <= e.at && p.resolved_at.is_none_or(|r| r >= e.at)) {
            p.acknowledged_at.get_or_insert(e.at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        format!("2026-12-23T{s}:00Z").parse().unwrap()
    }

    fn tr(t: &str, to: HealthState, when: &str) -> Transition {
        Transition { trigger_id: t.into(), asset: "db1".into(), from: HealthState::Ok, to, at: at(when), severity: Severity::Critical }
    }

    #[test]
    fn a_replay_of_the_ledger_equals_the_fold_of_its_transitions() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "moni", "watch");
        let trs = [tr("disk", HealthState::Problem, "10:00"), tr("disk", HealthState::Ok, "10:05"), tr("disk", HealthState::Problem, "11:00"), tr("cpu", HealthState::Problem, "11:01")];
        let mut folded = Vec::new();
        for t in &trs {
            apply_transition(&mut folded, t);
            s.record(&Entry::of(t, "moni")).unwrap();
        }
        s.record(&Entry { at: at("11:02"), kind: Kind::Acknowledged, trigger: "disk".into(), asset: "db1".into(), by: "ann".into(), severity: None, text: String::new() }).unwrap();
        let back = replay(&s.ledger());
        assert_eq!(back.len(), folded.len());
        for (a, b) in back.iter().zip(&folded) {
            assert_eq!((&a.trigger_id, a.opened_at, a.resolved_at), (&b.trigger_id, b.opened_at, b.resolved_at));
        }
        assert_eq!(back[1].acknowledged_at, Some(at("11:02")), "the acknowledgement lands on the open one");
        assert!(back[0].acknowledged_at.is_none());
    }

    #[test]
    fn the_ledger_is_read_by_key_and_time_and_skips_a_broken_line() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::at(d.path());
        s.record(&Entry::of(&tr("disk", HealthState::Problem, "10:00"), "moni")).unwrap();
        fs::write(d.path().join(LEDGER), format!("{}not json\n", fs::read_to_string(d.path().join(LEDGER)).unwrap())).unwrap();
        s.record(&Entry::of(&tr("cpu", HealthState::Problem, "10:30"), "moni")).unwrap();
        assert_eq!(s.ledger().len(), 2);
        assert_eq!(s.read(&Filter { trigger: "cpu".into(), ..Default::default() }).len(), 1);
        assert_eq!(s.read(&Filter { since: Some(at("10:10")), ..Default::default() })[0].trigger, "cpu");
    }
}
