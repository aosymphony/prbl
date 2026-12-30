//! THE READERS over the substrate's tree `<data>/state/prbl/<source>/<scope>`:
//! which stores there are, the occurrences of one (the open ones as its
//! source last saved them, the resolved ones from its ledger), its groups,
//! and what a list of raises would do to it. Nothing here writes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use prbl_lib_core::{HealthState, Problem, Severity};
use prbl_lib_store::{replay, Outcome, ProblemStore, Raise};
use serde_json::{json, Value};

/// One store: a source's scope.
#[derive(Debug, Clone)]
pub struct Scope {
    pub source: String,
    pub scope: String,
    pub store: ProblemStore,
}

/// A source or a scope as a name: it becomes a directory, so lowercase
/// letters, digits, `-`, `_` and `.`, a letter or digit first, at most 63.
pub fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_lowercase() || f.is_ascii_digit()) && s.len() <= 63 && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || matches!(x, '-' | '_' | '.'))
}

/// The substrate's tree under the data root.
pub fn tree(data: &Path) -> PathBuf {
    data.join("state").join("prbl")
}

fn dirs(d: &Path) -> Result<Vec<String>, String> {
    let rd = match std::fs::read_dir(d) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", d.display())),
    };
    let mut out: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect();
    out.sort();
    Ok(out)
}

/// The stores there are, by source and scope; `source` and `scope` narrow
/// (empty = every one). A tree that is not there yet has none.
pub fn stores(data: &Path, source: &str, scope: &str) -> Result<Vec<Scope>, String> {
    let root = tree(data);
    let mut out = Vec::new();
    for s in dirs(&root)?.into_iter().filter(|s| source.is_empty() || s == source) {
        for sc in dirs(&root.join(&s))?.into_iter().filter(|x| scope.is_empty() || x == scope) {
            out.push(Scope { store: ProblemStore::at(root.join(&s).join(&sc)), source: s.clone(), scope: sc });
        }
    }
    Ok(out)
}

/// One occurrence: a key being wrong on an asset, from when to when.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub source: String,
    pub scope: String,
    pub problem: Problem2,
}

/// The fields of a problem an occurrence shows (the core's `Problem` has no
/// equality).
#[derive(Debug, Clone, PartialEq)]
pub struct Problem2 {
    pub key: String,
    pub asset: String,
    pub severity: Severity,
    pub opened_at: DateTime<Utc>,
    pub acknowledged_at: Option<DateTime<Utc>>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub suppressed: Option<String>,
    pub group: Option<String>,
}

impl From<&Problem> for Problem2 {
    fn from(p: &Problem) -> Self {
        Self { key: p.trigger_id.clone(), asset: p.asset.clone(), severity: p.severity, opened_at: p.opened_at, acknowledged_at: p.acknowledged_at, resolved_at: p.resolved_at, suppressed: p.suppressed.clone(), group: p.group.clone() }
    }
}

pub fn severity_str(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
}

impl Occurrence {
    pub fn is_open(&self) -> bool {
        self.problem.resolved_at.is_none()
    }

    pub fn state(&self) -> &'static str {
        if self.is_open() {
            "open"
        } else {
            "resolved"
        }
    }

    /// The row a list and the GUI read.
    pub fn row(&self) -> Value {
        let p = &self.problem;
        json!({
            "source": self.source,
            "scope": self.scope,
            "key": p.key,
            "asset": p.asset,
            "severity": severity_str(p.severity),
            "state": self.state(),
            "opened_at": p.opened_at,
            "acknowledged_at": p.acknowledged_at,
            "resolved_at": p.resolved_at,
            "suppressed": p.suppressed,
            "group": p.group,
        })
    }

    /// Does it stand with these filters? `state`: open, resolved, all;
    /// `severity`: all or one; `group`: empty or a group's id.
    pub fn hit(&self, state: &str, severity: &str, group: &str) -> bool {
        (state == "all" || state == self.state()) && (severity == "all" || severity == severity_str(self.problem.severity)) && (group.is_empty() || self.problem.group.as_deref() == Some(group))
    }
}

/// THE OCCURRENCES OF ONE STORE. What the source last saved is taken as it
/// is (it knows the acknowledgement, the suppression and the group); the
/// ledger adds every occurrence the save no longer holds — the resolved
/// ones — and, for a store that was never saved, the open ones too. The
/// open ones first, then the newest first.
pub fn occurrences(sc: &Scope) -> Result<Vec<Occurrence>, String> {
    let saved = sc.store.open()?;
    let was_saved = saved.is_some();
    let mut out: Vec<Problem2> = saved.map(|o| o.problems.iter().map(Problem2::from).collect()).unwrap_or_default();
    let have: BTreeSet<(String, String, DateTime<Utc>)> = out.iter().map(|p| (p.key.clone(), p.asset.clone(), p.opened_at)).collect();
    for p in replay(&sc.store.ledger()).iter().map(Problem2::from) {
        if have.contains(&(p.key.clone(), p.asset.clone(), p.opened_at)) || (was_saved && p.resolved_at.is_none()) {
            continue;
        }
        out.push(p);
    }
    out.sort_by(|a, b| a.resolved_at.is_some().cmp(&b.resolved_at.is_some()).then(b.opened_at.cmp(&a.opened_at)).then(a.key.cmp(&b.key)).then(a.asset.cmp(&b.asset)));
    Ok(out.into_iter().map(|problem| Occurrence { source: sc.source.clone(), scope: sc.scope.clone(), problem }).collect())
}

/// THE GROUPS OF ONE STORE as rows: the source's correlated event, with the
/// source, the scope and the open occurrences that carry its id.
pub fn groups(sc: &Scope) -> Result<Vec<Value>, String> {
    let Some(saved) = sc.store.open()? else {
        return Ok(Vec::new());
    };
    saved
        .groups
        .iter()
        .map(|g| {
            let mut v = serde_json::to_value(g).map_err(|e| e.to_string())?;
            v["source"] = json!(sc.source);
            v["scope"] = json!(sc.scope);
            v["occurrences"] = json!(saved.problems.iter().filter(|p| p.group.as_deref() == Some(g.id.as_str())).map(|p| Occurrence { source: sc.source.clone(), scope: sc.scope.clone(), problem: p.into() }.row()).collect::<Vec<_>>());
            Ok(v)
        })
        .collect()
}

/// A moment as it is typed: RFC 3339, or a day (its first moment, UTC).
pub fn moment(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).ok().or_else(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0).map(|d| d.and_utc()))
}

/// WHAT A LIST OF RAISES WOULD DO to the open occurrences, in order —
/// the store's own rule (`prbl_lib_store::raise`): `problem` opens once,
/// `ok` resolves what is open, all else changes nothing.
pub fn plan(open: &[Problem], raises: &[Raise]) -> Vec<Outcome> {
    let mut now: BTreeMap<(String, String), Severity> = open.iter().filter(|p| p.resolved_at.is_none()).map(|p| ((p.trigger_id.clone(), p.asset.clone()), p.severity)).collect();
    raises
        .iter()
        .map(|r| {
            let k = (r.key.clone(), r.asset.clone());
            match (now.get(&k).copied(), r.state == HealthState::Problem) {
                (None, true) => {
                    now.insert(k, r.severity);
                    Outcome::Opened
                }
                (Some(s), true) if s < r.severity => {
                    now.insert(k, r.severity);
                    Outcome::Worsened
                }
                (Some(_), false) => {
                    now.remove(&k);
                    Outcome::Resolved
                }
                _ => Outcome::Unchanged,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use prbl_lib_store::{raise, Entry, Kind, OpenProblems};

    fn at(s: &str) -> DateTime<Utc> {
        format!("2026-12-23T{s}:00Z").parse().unwrap()
    }

    fn r(key: &str, asset: &str, state: HealthState, when: &str) -> Raise {
        Raise { key: key.into(), asset: asset.into(), severity: Severity::Critical, state, at: at(when) }
    }

    fn scope(data: &Path, source: &str, scope: &str) -> Scope {
        Scope { source: source.into(), scope: scope.into(), store: ProblemStore::at(tree(data).join(source).join(scope)) }
    }

    // tests: list occurrences
    #[test]
    fn the_stores_are_found_by_source_and_scope_and_a_missing_tree_has_none() {
        let d = tempfile::tempdir().unwrap();
        assert!(stores(d.path(), "", "").unwrap().is_empty());
        for (s, sc) in [("moni", "watch"), ("moni", "watch-family-prot"), ("wfen", "runs")] {
            raise(&scope(d.path(), s, sc).store, s, &r("k", "a", HealthState::Problem, "10:00")).unwrap();
        }
        std::fs::write(tree(d.path()).join("a-file"), "").unwrap();
        let names = |v: Vec<Scope>| v.into_iter().map(|s| format!("{}/{}", s.source, s.scope)).collect::<Vec<_>>();
        assert_eq!(names(stores(d.path(), "", "").unwrap()), ["moni/watch", "moni/watch-family-prot", "wfen/runs"]);
        assert_eq!(names(stores(d.path(), "moni", "").unwrap()), ["moni/watch", "moni/watch-family-prot"]);
        assert_eq!(names(stores(d.path(), "", "runs").unwrap()), ["wfen/runs"]);
        assert!(stores(d.path(), "none", "").unwrap().is_empty());
    }

    // tests: list occurrences, show occurrence
    #[test]
    fn the_open_ones_come_from_the_save_and_the_resolved_ones_from_the_ledger() {
        let d = tempfile::tempdir().unwrap();
        let sc = scope(d.path(), "wfen", "runs");
        raise(&sc.store, "wfen", &r("wfen:backup", "ao01", HealthState::Problem, "01:00")).unwrap();
        raise(&sc.store, "wfen", &r("wfen:backup", "ao01", HealthState::Ok, "02:00")).unwrap();
        raise(&sc.store, "wfen", &r("wfen:backup", "ao01", HealthState::Problem, "03:00")).unwrap();
        raise(&sc.store, "wfen", &r("wfen:copy", "ao02", HealthState::Problem, "02:30")).unwrap();
        let all = occurrences(&sc).unwrap();
        let seen: Vec<(&str, &str, DateTime<Utc>)> = all.iter().map(|o| (o.problem.key.as_str(), o.state(), o.problem.opened_at)).collect();
        assert_eq!(seen, [("wfen:backup", "open", at("03:00")), ("wfen:copy", "open", at("02:30")), ("wfen:backup", "resolved", at("01:00"))]);
        assert_eq!(all[2].problem.resolved_at, Some(at("02:00")));
        assert_eq!(all.iter().filter(|o| o.hit("open", "all", "")).count(), 2);
        assert_eq!(all.iter().filter(|o| o.hit("resolved", "critical", "")).count(), 1);
        assert_eq!(all.iter().filter(|o| o.hit("all", "info", "")).count(), 0);
        assert_eq!(all[0].row()["severity"], "critical");
    }

    // tests: list occurrences
    #[test]
    fn a_saved_store_wins_over_its_ledger_for_what_is_open_and_keeps_group_and_suppression() {
        let d = tempfile::tempdir().unwrap();
        let sc = scope(d.path(), "moni", "watch");
        // the ledger says two are open; the source's last save holds one, grouped and suppressed
        for k in ["disk", "cpu"] {
            sc.store.record(&Entry { at: at("10:00"), kind: Kind::Opened, trigger: k.into(), asset: "db1".into(), by: "moni".into(), severity: Some(Severity::Warning), text: String::new() }).unwrap();
        }
        let p = Problem { trigger_id: "disk".into(), asset: "db1".into(), severity: Severity::Warning, opened_at: at("10:00"), acknowledged_at: Some(at("10:05")), resolved_at: None, suppressed: Some("maintenance:w1".into()), group: Some("g1".into()) };
        sc.store.save_open(&OpenProblems { problems: vec![p], groups: vec![], saved_at: Some(at("10:06")) }).unwrap();
        let all = occurrences(&sc).unwrap();
        assert_eq!(all.len(), 1, "cpu is no longer in the save: not open, and never resolved in the ledger");
        assert_eq!((all[0].problem.group.as_deref(), all[0].problem.suppressed.as_deref()), (Some("g1"), Some("maintenance:w1")));
        assert!(all[0].hit("open", "warning", "g1") && !all[0].hit("open", "all", "g2"));
        // a store never saved: the ledger alone
        let l = scope(d.path(), "moni", "ledger-only");
        l.store.record(&Entry { at: at("11:00"), kind: Kind::Opened, trigger: "net".into(), asset: "sw1".into(), by: "moni".into(), severity: None, text: String::new() }).unwrap();
        assert_eq!(occurrences(&l).unwrap()[0].state(), "open");
    }

    // tests: list occurrences
    #[test]
    fn a_store_that_does_not_read_is_an_error_of_that_store() {
        let d = tempfile::tempdir().unwrap();
        let sc = scope(d.path(), "moni", "watch");
        std::fs::create_dir_all(sc.store.dir()).unwrap();
        std::fs::write(sc.store.dir().join("problems.json"), "{ not json").unwrap();
        assert!(occurrences(&sc).unwrap_err().contains("problems.json"));
        assert!(groups(&sc).is_err());
    }

    // tests: list groups, show group
    #[test]
    fn a_group_is_the_sources_correlated_event_with_its_open_occurrences() {
        let d = tempfile::tempdir().unwrap();
        let sc = scope(d.path(), "moni", "watch");
        std::fs::create_dir_all(sc.store.dir()).unwrap();
        let text = r#"{"problems":[
            {"trigger_id":"disk","asset":"db1","severity":"critical","opened_at":"2026-12-23T10:00:00Z","group":"same:disk@20261223T100000Z"},
            {"trigger_id":"disk","asset":"db2","severity":"critical","opened_at":"2026-12-23T10:01:00Z","group":"same:disk@20261223T100000Z"},
            {"trigger_id":"cpu","asset":"db1","severity":"warning","opened_at":"2026-12-23T10:02:00Z"}],
          "groups":[{"id":"same:disk@20261223T100000Z","rule":"same","key":{"trigger":"disk"},"count":2,"first_seen":"2026-12-23T10:00:00Z","last_seen":"2026-12-23T10:01:00Z","members":["disk@db1","disk@db2"],"state":"open","window":"10m"}],
          "saved_at":"2026-12-23T10:03:00Z"}"#;
        std::fs::write(sc.store.dir().join("problems.json"), text).unwrap();
        let g = match groups(&sc) {
            Ok(g) => g,
            // the window's and the state's written form are the correlator's: this test pins the reader, not them
            Err(e) => panic!("the fixture is not the correlator's form: {e}"),
        };
        assert_eq!(g.len(), 1);
        assert_eq!((g[0]["id"].as_str(), g[0]["source"].as_str(), g[0]["count"].as_u64()), (Some("same:disk@20261223T100000Z"), Some("moni"), Some(2)));
        assert_eq!(g[0]["occurrences"].as_array().unwrap().len(), 2);
        assert!(groups(&scope(d.path(), "moni", "none")).unwrap().is_empty());
    }

    // tests: show ledger
    #[test]
    fn a_moment_is_rfc_3339_or_a_day() {
        assert_eq!(moment("2026-12-23T10:00:00Z"), Some(at("10:00")));
        assert_eq!(moment("2026-12-23T11:00:00+01:00"), Some(at("10:00")));
        assert_eq!(moment(" 2026-12-23 "), Some(at("00:00")));
        assert!(moment("yesterday").is_none() && moment("").is_none());
    }

    // tests: raise occurrence
    #[test]
    fn a_name_is_what_may_be_a_directory() {
        assert!(is_name("moni") && is_name("watch-family-prot") && is_name("a.b_c") && is_name("9x"));
        assert!(!is_name("") && !is_name("..") && !is_name("a/b") && !is_name("Moni") && !is_name("-x") && !is_name(&"a".repeat(64)));
    }

    // tests: raise occurrences
    #[test]
    fn the_plan_of_a_list_of_raises_is_what_the_store_then_does() {
        let d = tempfile::tempdir().unwrap();
        let sc = scope(d.path(), "backup", "raised");
        raise(&sc.store, "backup", &r("copy", "nas1", HealthState::Problem, "01:00")).unwrap();
        let list = [r("copy", "nas1", HealthState::Problem, "02:00"), r("copy", "nas1", HealthState::Ok, "02:10"), r("copy", "nas1", HealthState::Ok, "02:20"), r("sync", "nas2", HealthState::Problem, "02:30"), r("sync", "nas2", HealthState::Problem, "02:40")];
        let planned = plan(&sc.store.open().unwrap().unwrap().problems, &list);
        assert_eq!(planned, [Outcome::Unchanged, Outcome::Resolved, Outcome::Unchanged, Outcome::Opened, Outcome::Unchanged]);
        let done: Vec<Outcome> = list.iter().map(|x| raise(&sc.store, "backup", x).unwrap()).collect();
        assert_eq!(planned, done);
    }
}
