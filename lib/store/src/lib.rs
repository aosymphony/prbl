//! # prbl-lib-store — where problems are kept.
//!
//! One store per source and scope of what raises problems: moni's general
//! watch keeps its problems in `$AO_DATA/state/prbl/moni/watch`, the watch
//! of a family scope in `…/moni/watch-family-<f>`.
//!
//! - `problems.json` — the open problems and their groups as the source last
//!   saw them, with the time it saved them; rewritten atomically, a reader
//!   never sees half of it.
//! - `acks.jsonl` — the acknowledgements, one per line, appended and synced;
//!   the source applies them to its open problems.
//! - `ledger.jsonl` — every change of every occurrence, who and when
//!   ([`ledger`]): opened, resolved, acknowledged, noted, suppressed,
//!   grouped, attributed, evidence.
//!
//! THE FIRST USE ADOPTS what the source kept itself before (moni's
//! `acks.jsonl` in its watch directory): it is COPIED once, never moved or
//! deleted — the old file stays the user's.

#![forbid(unsafe_code)]

pub mod ledger;
pub mod raise;
pub mod recur;
pub use ledger::{replay, Entry, Filter, Kind};
pub use raise::{alerts_of, raise, raise_linked, Outcome, Raise};
pub use recur::{recurring, trend, Recurring};

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use prbl_lib_core::Problem;
use serde::{Deserialize, Serialize};

/// One acknowledgement: who said, when, that someone is on the problem of
/// this trigger on this asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ack {
    pub trigger: String,
    pub asset: String,
    pub at: DateTime<Utc>,
    pub by: String,
}

/// What a source last saved: its open problems and their groups.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpenProblems {
    #[serde(default)]
    pub problems: Vec<Problem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<msgh_lib::Correlated>,
    #[serde(default)]
    pub saved_at: Option<DateTime<Utc>>,
}

/// The problems of one source and scope.
#[derive(Debug, Clone)]
pub struct ProblemStore {
    dir: PathBuf,
}

const PROBLEMS: &str = "problems.json";
const ACKS: &str = "acks.jsonl";

impl ProblemStore {
    /// A store in this directory.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The store of a source's scope under the data root:
    /// `<data>/state/prbl/<source>/<scope>`.
    pub fn under(data: &Path, source: &str, scope: &str) -> Self {
        let store = Self::at(data.join("state").join("prbl").join(source).join(scope));
        // THE SUBSTRATE WAS NAMED `probl` for its first day (2026-11-11): a
        // store kept under that name is copied once into its place, never
        // moved or deleted
        let old = data.join("state").join("probl").join(source).join(scope);
        if !store.dir.exists() && old.is_dir() {
            if let Ok(rd) = fs::read_dir(&old) {
                let _ = fs::create_dir_all(&store.dir);
                for e in rd.flatten() {
                    if e.path().is_file() {
                        let _ = fs::copy(e.path(), store.dir.join(e.file_name()));
                    }
                }
            }
        }
        store
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Copy what the source kept before (its `acks.jsonl`) once, when this
    /// store has none yet. The old file is left as it is. True when copied.
    pub fn adopt_acks(&self, legacy_dir: &Path) -> Result<bool, String> {
        let old = legacy_dir.join(ACKS);
        let new = self.dir.join(ACKS);
        if new.exists() || !old.is_file() || legacy_dir == self.dir {
            return Ok(false);
        }
        fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        fs::copy(&old, &new).map_err(|e| format!("{} → {}: {e}", old.display(), new.display()))?;
        Ok(true)
    }

    /// Every acknowledgement, oldest first; a line that is not one is skipped.
    pub fn acks(&self) -> Vec<Ack> {
        fs::read_to_string(self.dir.join(ACKS))
            .map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
            .unwrap_or_default()
    }

    /// Append an acknowledgement; durable when this returns.
    pub fn acknowledge(&self, ack: &Ack) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let p = self.dir.join(ACKS);
        let line = serde_json::to_string(ack).map_err(|e| e.to_string())?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| format!("{}: {e}", p.display()))?;
        f.write_all(format!("{line}\n").as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("{}: {e}", p.display()))?;
        self.record(&Entry { at: ack.at, kind: Kind::Acknowledged, trigger: ack.trigger.clone(), asset: ack.asset.clone(), by: ack.by.clone(), severity: None, text: String::new() })
    }

    /// Save the open problems and their groups: whole, and on the disk when
    /// this returns.
    pub fn save_open(&self, open: &OpenProblems) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let tmp = self.dir.join(format!(".{PROBLEMS}.{}", std::process::id()));
        let json = serde_json::to_vec_pretty(open).map_err(|e| e.to_string())?;
        // the bytes before the name, the name before "saved": a node that
        // loses its power has the old set or the new one, never an empty file
        fs::File::create(&tmp).and_then(|mut f| f.write_all(&json).and_then(|_| f.sync_all())).map_err(|e| format!("{}: {e}", tmp.display()))?;
        fs::rename(&tmp, self.dir.join(PROBLEMS)).and_then(|_| fs::File::open(&self.dir)?.sync_all()).map_err(|e| format!("{}: {e}", self.dir.display()))
    }

    /// The open problems as the ledger tells them (no groups: the next raise
    /// makes them again); none when the ledger is empty too.
    fn from_ledger(&self) -> Option<OpenProblems> {
        let entries = self.ledger();
        let saved_at = entries.last().map(|e| e.at)?;
        let problems = replay(&entries).into_iter().filter(|p| p.resolved_at.is_none()).collect();
        Some(OpenProblems { problems, groups: Vec::new(), saved_at: Some(saved_at) })
    }

    /// What was last saved; none before the first save. An empty file (a
    /// node that lost its power while it was written) says nothing: the
    /// ledger does.
    pub fn open(&self) -> Result<Option<OpenProblems>, String> {
        let p = self.dir.join(PROBLEMS);
        match fs::read_to_string(&p) {
            Ok(t) if t.trim().is_empty() => Ok(self.from_ledger()),
            Ok(t) => serde_json::from_str(&t).map(Some).map_err(|e| format!("{}: {e}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prbl_lib_core::{HealthState, Severity};

    fn ack(t: &str) -> Ack {
        Ack { trigger: t.into(), asset: "a".into(), at: "2026-11-11T10:00:00Z".parse().unwrap(), by: "ann".into() }
    }

    #[test]
    fn acknowledgements_are_appended_and_read_back_in_order() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "moni", "watch");
        assert!(s.acks().is_empty());
        s.acknowledge(&ack("t1")).unwrap();
        s.acknowledge(&ack("t2")).unwrap();
        assert_eq!(s.acks(), vec![ack("t1"), ack("t2")]);
        assert!(s.dir().ends_with("state/prbl/moni/watch"));
    }

    #[test]
    fn a_store_kept_under_the_first_name_is_copied_once() {
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join("state/probl/moni/watch");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(ACKS), format!("{}\n", serde_json::to_string(&ack("kept")).unwrap())).unwrap();
        let s = ProblemStore::under(d.path(), "moni", "watch");
        assert_eq!(s.acks(), vec![ack("kept")]);
        assert!(old.join(ACKS).is_file(), "the old store stays");
    }

    #[test]
    fn the_old_acknowledgements_are_copied_once_and_left_in_place() {
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join("moni/watch");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(ACKS), format!("{}\n", serde_json::to_string(&ack("old")).unwrap())).unwrap();
        let s = ProblemStore::under(d.path(), "moni", "watch");
        assert!(s.adopt_acks(&old).unwrap());
        assert!(old.join(ACKS).is_file(), "the old file stays");
        assert_eq!(s.acks(), vec![ack("old")]);
        s.acknowledge(&ack("new")).unwrap();
        assert!(!s.adopt_acks(&old).unwrap(), "only once");
        assert_eq!(s.acks().len(), 2);
    }

    #[test]
    fn the_open_problems_round_trip_and_an_empty_file_is_none() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::at(d.path());
        assert!(s.open().unwrap().is_none());
        let p = Problem {
            trigger_id: "t".into(),
            asset: "a".into(),
            severity: Severity::Critical,
            opened_at: "2026-11-11T10:00:00Z".parse().unwrap(),
            acknowledged_at: None,
            resolved_at: None,
            suppressed: None,
            group: None,
        };
        let at = "2026-11-11T10:05:00Z".parse().unwrap();
        s.save_open(&OpenProblems { problems: vec![p], groups: vec![], saved_at: Some(at) }).unwrap();
        let back = s.open().unwrap().unwrap();
        assert_eq!(back.problems.len(), 1);
        assert_eq!(back.saved_at, Some(at));
        fs::write(d.path().join(PROBLEMS), "").unwrap();
        assert!(s.open().unwrap().is_none());
    }

    #[test]
    fn an_emptied_file_does_not_end_the_open_problems() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::at(d.path());
        let r = |key: &str, state| Raise { key: key.into(), asset: "db1".into(), severity: Severity::Critical, state, at: "2026-11-11T10:00:00Z".parse().unwrap() };
        for (k, st) in [("disk", HealthState::Problem), ("net", HealthState::Problem), ("net", HealthState::Ok)] {
            raise(&s, "moni", &r(k, st)).unwrap();
        }
        fs::write(d.path().join(PROBLEMS), "").unwrap();
        let open = s.open().unwrap().expect("the ledger has them");
        assert_eq!(open.problems.iter().map(|p| p.trigger_id.as_str()).collect::<Vec<_>>(), ["disk"]);
        // and it stays open through the next raise of another one
        raise(&s, "moni", &r("cpu", HealthState::Problem)).unwrap();
        assert_eq!(s.open().unwrap().unwrap().problems.len(), 2);
    }
}
