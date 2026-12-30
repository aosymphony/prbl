//! RAISE — how any family, and any foreign event source, opens and resolves
//! an occurrence in the substrate.
//!
//! - [`raise`] folds one state into a store through the core's
//!   `apply_transition`: `problem` opens the occurrence of the key on the
//!   asset once (a second raise of an open one changes nothing but its
//!   severity, upwards), `ok` resolves it; each change is a ledger entry,
//!   who = the source, written before the set of the open ones: a program
//!   that dies between the two leaves a change that is raised again, never
//!   one nobody recorded;
//! - [`alerts_of`] reads the Alertmanager webhook shape (`{"alerts": [...]}`,
//!   `status` firing or resolved, `labels.alertname`, `labels.instance`,
//!   `labels.severity`, `startsAt`/`endsAt`) and one raise per line of
//!   JSONL (`{"key", "asset", "severity", "state", "at"}`).

use chrono::{DateTime, Utc};
use prbl_lib_core::{apply_transition, HealthState, Problem, Severity, Transition};
use serde::{Deserialize, Serialize};

use crate::{Entry, Kind, OpenProblems, ProblemStore};

/// One state of one key on one asset, as a source says it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Raise {
    /// what is wrong: a trigger, a card (`wfen:<card>`), an alert name
    pub key: String,
    pub asset: String,
    #[serde(default)]
    pub severity: Severity,
    /// `problem` or `ok`
    pub state: HealthState,
    pub at: DateTime<Utc>,
}

/// What a raise did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Opened,
    Resolved,
    /// open already, and worse than it was
    Worsened,
    /// already open, or nothing open to resolve
    Unchanged,
}

/// Raise one state into the store; `source` is who raised it.
///
/// Raises of several processes take turns (the store's lock file): two runs
/// that fail in the same moment both stay open.
pub fn raise(store: &ProblemStore, source: &str, r: &Raise) -> Result<Outcome, String> {
    raise_with(store, source, r, |_| Vec::new())
}

/// [`raise`], and the open occurrences of the store grouped: those on one
/// asset, and those on assets that depend on it, opened within a day of each
/// other, are one group whose root is the asset the others depend on.
/// `upstream` says what an occurrence's asset depends on.
pub fn raise_linked(store: &ProblemStore, source: &str, r: &Raise, upstream: impl Fn(&Problem) -> Vec<String>) -> Result<Outcome, String> {
    raise_with(store, source, r, |open| regroup(open, source, r.at, &upstream))
}

fn raise_with(store: &ProblemStore, source: &str, r: &Raise, group: impl FnOnce(&mut OpenProblems) -> Vec<Entry>) -> Result<Outcome, String> {
    if r.key.trim().is_empty() || r.asset.trim().is_empty() {
        return Err("an occurrence needs a key and an asset".into());
    }
    let _turn = turn(store)?;
    let mut open = store.open()?.unwrap_or_default();
    // the end of an alert that was opened before its labels were part of the
    // key: its problem lies under the plain name
    let plain = r.key.split_once('{').filter(|_| r.state != HealthState::Problem && r.key.ends_with('}')).map(|(k, _)| Raise { key: k.into(), ..r.clone() });
    let is_open = |r: &Raise| open.problems.iter().any(|p| p.trigger_id == r.key && p.asset == r.asset && p.resolved_at.is_none());
    let r = plain.as_ref().filter(|p| !is_open(r) && is_open(p)).unwrap_or(r);
    let was_open = open.problems.iter().any(|p| p.trigger_id == r.key && p.asset == r.asset && p.resolved_at.is_none());
    let to = if r.state == HealthState::Problem { HealthState::Problem } else { HealthState::Ok };
    let from = if was_open { HealthState::Problem } else { HealthState::Ok };
    let outcome = match (was_open, to) {
        (false, HealthState::Problem) => Outcome::Opened,
        (true, HealthState::Ok) => Outcome::Resolved,
        (true, HealthState::Problem) => return worsen(store, source, r, open),
        _ => return Ok(Outcome::Unchanged),
    };
    let tr = Transition { trigger_id: r.key.clone(), asset: r.asset.clone(), from, to, at: r.at, severity: r.severity };
    apply_transition(&mut open.problems, &tr);
    // a resolved occurrence leaves the open set; the ledger keeps it
    open.problems.retain(|p| p.resolved_at.is_none());
    let grouped = group(&mut open);
    store.record(&Entry::of(&tr, source))?;
    for e in &grouped {
        store.record(e)?;
    }
    store.save_open(&OpenProblems { saved_at: Some(r.at), ..open })?;
    Ok(outcome)
}

/// An open occurrence raised again: its severity goes up, never down (the
/// one that opened it may still see it as it was).
fn worsen(store: &ProblemStore, source: &str, r: &Raise, mut open: OpenProblems) -> Result<Outcome, String> {
    let Some(p) = open.problems.iter_mut().find(|p| p.trigger_id == r.key && p.asset == r.asset && p.resolved_at.is_none() && p.severity < r.severity) else { return Ok(Outcome::Unchanged) };
    p.severity = r.severity;
    store.record(&Entry { at: r.at, kind: Kind::Worsened, trigger: r.key.clone(), asset: r.asset.clone(), by: source.into(), severity: Some(r.severity), text: String::new() })?;
    store.save_open(&OpenProblems { saved_at: Some(r.at), ..open })?;
    Ok(Outcome::Worsened)
}

/// How far apart two occurrences of one group open.
const GROUP_RULES: &str = "rules:\n  - name: asset\n    key: [asset]\n    asset: asset\n    window: 1d\n";

/// Group the open occurrences by asset and dependency; a ledger entry for
/// each that came into a group.
fn regroup(open: &mut OpenProblems, source: &str, at: DateTime<Utc>, upstream: impl Fn(&Problem) -> Vec<String>) -> Vec<Entry> {
    let rules = msgh_lib::RuleSet::from_yaml(GROUP_RULES).expect("the group rules parse");
    let topology = msgh_lib::Topology::new(open.problems.iter().map(|p| (p.asset.clone(), upstream(p))));
    let id = |p: &Problem| format!("{}@{}", p.trigger_id, p.asset);
    let mut events: Vec<msgh_lib::Event> = open.problems.iter().map(|p| msgh_lib::Event::new(id(p), p.opened_at).attr("asset", p.asset.clone())).collect();
    events.sort_by_key(|e| e.at);
    // one occurrence alone is no group; a parent takes the ones merged into it
    open.groups = msgh_lib::correlate_with(&events, &rules, &topology, None).into_iter().filter(|g| g.merged_into.is_none() && g.members.len() > 1).collect();
    let mut entries = Vec::new();
    for p in &mut open.problems {
        let of = open.groups.iter().find(|g| g.members.contains(&id(p))).map(|g| g.id.clone());
        if let Some(g) = of.as_ref().filter(|g| p.group.as_ref() != Some(*g)) {
            entries.push(Entry { at, kind: Kind::Grouped, trigger: p.trigger_id.clone(), asset: p.asset.clone(), by: source.into(), severity: None, text: g.clone() });
        }
        p.group = of;
    }
    entries
}

/// The store's lock, held until the file is dropped.
fn turn(store: &ProblemStore) -> Result<std::fs::File, String> {
    let p = store.dir().join(LOCK);
    let named = |e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(store.dir()).map_err(named)?;
    let f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(named)?;
    f.lock().map_err(named)?;
    Ok(f)
}

const LOCK: &str = ".raise.lock";

#[derive(Deserialize)]
struct Webhook {
    alerts: Vec<Alert>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Alert {
    #[serde(default)]
    status: String,
    #[serde(default)]
    labels: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    ends_at: Option<DateTime<Utc>>,
}

/// What an alert is about: its instance, else its job, else the narrowest
/// thing it names. An alert on a whole cluster names none of them; it is
/// one all the same.
fn asset_of(labels: &std::collections::BTreeMap<String, String>) -> String {
    asset_label(labels).and_then(|l| labels.get(l)).cloned().unwrap_or_else(|| "(no instance)".into())
}

fn asset_label(labels: &std::collections::BTreeMap<String, String>) -> Option<&'static str> {
    ["instance", "job", "node", "host", "pod", "service", "deployment", "namespace", "cluster"].into_iter().find(|l| labels.get(*l).is_some_and(|v| !v.trim().is_empty()))
}

/// Labels that say where an alert comes from or how bad it is, not what it
/// is about.
const COMMON: &[&str] = &["alertname", "severity", "job", "prometheus", "monitor", "replica", "env", "environment", "team", "region", "datacenter"];

/// What is wrong: the alert's name, with the labels that tell it from
/// another alert of the same name on the same asset
/// (`DiskFull{device=sda1}`): two full disks are two problems, and the end
/// of one is not the end of the other.
fn key_of(labels: &std::collections::BTreeMap<String, String>) -> String {
    let name = labels.get("alertname").cloned().unwrap_or_default();
    let asset = asset_label(labels);
    let more: Vec<String> = labels.iter().filter(|(k, v)| !COMMON.contains(&k.as_str()) && asset != Some(k.as_str()) && !v.is_empty()).map(|(k, v)| format!("{k}={v}")).collect();
    if name.is_empty() || more.is_empty() {
        name
    } else {
        format!("{name}{{{}}}", more.join(","))
    }
}

fn severity_of(s: &str) -> Severity {
    match s.to_ascii_lowercase().as_str() {
        "critical" | "error" | "page" | "high" => Severity::Critical,
        "info" | "none" | "low" => Severity::Info,
        _ => Severity::Warning,
    }
}

/// The raises in a text: an Alertmanager webhook body, or JSONL of raises.
/// `now` stands in for a missing time.
pub fn alerts_of(text: &str, now: DateTime<Utc>) -> Result<Vec<Raise>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(w) = serde_json::from_str::<Webhook>(t) {
        return Ok(w
            .alerts
            .into_iter()
            .map(|a| {
                let firing = a.status != "resolved";
                Raise {
                    key: key_of(&a.labels),
                    asset: asset_of(&a.labels),
                    severity: severity_of(a.labels.get("severity").map(String::as_str).unwrap_or("")),
                    state: if firing { HealthState::Problem } else { HealthState::Ok },
                    at: if firing { a.starts_at } else { a.ends_at.or(a.starts_at) }.unwrap_or(now),
                }
            })
            .collect());
    }
    t.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, l)| {
            let mut v: serde_json::Value = serde_json::from_str(l).map_err(|e| format!("line {}: {e}", i + 1))?;
            if v.get("at").is_none() {
                v["at"] = serde_json::Value::String(now.to_rfc3339());
            }
            serde_json::from_value(v).map_err(|e| format!("line {}: {e}", i + 1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: raise occurrences
    #[test]
    fn two_disks_of_one_host_are_two_problems() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "alertmanager", "alerts");
        let now = at("03:00");
        let send = |status: &str, device: &str| {
            let hook = serde_json::json!({"alerts": [{"status": status, "labels": {"alertname": "DiskFull", "instance": "db1", "job": "node", "device": device}, "startsAt": now, "endsAt": now}]});
            alerts_of(&hook.to_string(), now).unwrap().iter().map(|r| raise(&s, "am", r).unwrap()).collect::<Vec<_>>()
        };
        // opened before the labels were part of the key
        raise(&s, "am", &Raise { key: "DiskFull".into(), asset: "db1".into(), severity: Severity::Warning, state: HealthState::Problem, at: now }).unwrap();
        assert_eq!(send("firing", "sda"), [Outcome::Opened]);
        assert_eq!(send("firing", "sdb"), [Outcome::Opened], "another disk is another problem");
        assert_eq!(send("resolved", "sda"), [Outcome::Resolved]);
        let open = || s.open().unwrap().unwrap().problems.iter().map(|p| (p.trigger_id.clone(), p.asset.clone())).collect::<Vec<_>>();
        assert!(open().contains(&("DiskFull{device=sdb}".into(), "db1".into())), "sdb is still full: {:?}", open());
        assert_eq!(send("resolved", "sdc"), [Outcome::Resolved], "the old one ends under its plain name");
        assert_eq!(open(), [("DiskFull{device=sdb}".to_string(), "db1".to_string())]);
    }

    fn at(s: &str) -> DateTime<Utc> {
        format!("2026-12-23T{s}:00Z").parse().unwrap()
    }

    fn r(state: HealthState, when: &str) -> Raise {
        Raise { key: "wfen:nightly-backup".into(), asset: "ao01".into(), severity: Severity::Critical, state, at: at(when) }
    }

    #[test]
    fn a_raise_opens_once_and_a_green_run_resolves() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "wfen", "runs");
        assert_eq!(raise(&s, "wfen", &r(HealthState::Problem, "01:00")).unwrap(), Outcome::Opened);
        assert_eq!(raise(&s, "wfen", &r(HealthState::Problem, "01:10")).unwrap(), Outcome::Unchanged);
        assert_eq!(s.open().unwrap().unwrap().problems.len(), 1);
        assert_eq!(raise(&s, "wfen", &r(HealthState::Ok, "02:00")).unwrap(), Outcome::Resolved);
        assert_eq!(raise(&s, "wfen", &r(HealthState::Ok, "02:10")).unwrap(), Outcome::Unchanged);
        assert!(s.open().unwrap().unwrap().problems.is_empty());
        let kinds: Vec<Kind> = s.ledger().iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Kind::Opened, Kind::Resolved]);
        assert_eq!(s.ledger()[0].by, "wfen");
    }

    #[test]
    fn an_open_occurrence_that_gets_worse_says_so() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "moni", "watch");
        let with = |severity, when| Raise { severity, ..r(HealthState::Problem, when) };
        raise(&s, "moni", &with(Severity::Warning, "01:00")).unwrap();
        assert_eq!(raise(&s, "moni", &with(Severity::Critical, "01:10")).unwrap(), Outcome::Worsened);
        assert_eq!(raise(&s, "moni", &with(Severity::Info, "01:20")).unwrap(), Outcome::Unchanged);
        let open = s.open().unwrap().unwrap().problems;
        assert_eq!((open.len(), open[0].severity, open[0].opened_at), (1, Severity::Critical, at("01:00")));
        assert_eq!(format!("{:?}", crate::replay(&s.ledger())), format!("{open:?}"), "the ledger tells the same");
    }

    /// The set of the open ones cannot be written (a program that dies in
    /// between leaves the same): the ledger has the change.
    #[test]
    fn a_change_is_in_the_ledger_before_it_is_in_the_open_set() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::at(d.path());
        std::fs::create_dir(d.path().join(format!(".problems.json.{}", std::process::id()))).unwrap();
        raise(&s, "wfen", &r(HealthState::Problem, "01:00")).unwrap_err();
        assert_eq!(s.ledger().len(), 1);
    }

    #[test]
    fn occurrences_on_an_asset_and_on_what_depends_on_it_are_one_group() {
        let d = tempfile::tempdir().unwrap();
        let s = ProblemStore::under(d.path(), "migr", "migrations");
        let one = |key: &str, asset: &str, state, when| Raise { key: key.into(), asset: asset.into(), severity: Severity::Critical, state, at: at(when) };
        // c depends on b: what is wrong on b is the root
        let up = |p: &Problem| if p.asset == "c" { vec!["b".to_string()] } else { vec![] };
        raise_linked(&s, "migr", &one("validate", "c", HealthState::Problem, "01:00"), up).unwrap();
        assert!(s.open().unwrap().unwrap().groups.is_empty(), "one alone is no group");
        raise_linked(&s, "migr", &one("job", "b", HealthState::Problem, "01:05"), up).unwrap();
        raise_linked(&s, "migr", &one("job", "z", HealthState::Problem, "01:06"), up).unwrap();
        let o = s.open().unwrap().unwrap();
        assert_eq!(o.groups.len(), 1, "{:?}", o.groups);
        assert_eq!((o.groups[0].root.as_deref(), o.groups[0].members.len()), (Some("b"), 2));
        let of = |a: &str| o.problems.iter().find(|p| p.asset == a).unwrap().group.clone();
        assert!(of("b").is_some() && of("b") == of("c") && of("z").is_none());
        assert_eq!(s.ledger().iter().filter(|e| e.kind == Kind::Grouped).count(), 2);
        // the root resolved: the other is alone again
        raise_linked(&s, "migr", &one("job", "b", HealthState::Ok, "02:00"), up).unwrap();
        let o = s.open().unwrap().unwrap();
        assert!(o.groups.is_empty() && o.problems.iter().all(|p| p.group.is_none()));
    }

    #[test]
    fn raises_at_the_same_moment_all_stay() {
        let d = tempfile::tempdir().unwrap();
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let s = ProblemStore::under(d.path(), "migr", "migrations");
                std::thread::spawn(move || raise(&s, "migr", &Raise { key: format!("migr:{i}"), ..r(HealthState::Problem, "01:00") }).unwrap())
            })
            .collect();
        assert!(threads.into_iter().all(|t| t.join().unwrap() == Outcome::Opened));
        let s = ProblemStore::under(d.path(), "migr", "migrations");
        assert_eq!(s.open().unwrap().unwrap().problems.len(), 16);
        assert_eq!(s.ledger().len(), 16);
    }

    #[test]
    fn alertmanager_webhooks_and_jsonl_are_read() {
        let hook = r#"{"alerts":[{"status":"firing","labels":{"alertname":"DiskFull","instance":"db1:9100","severity":"critical"},"startsAt":"2026-12-23T03:00:00Z"},
                                   {"status":"resolved","labels":{"alertname":"CpuHigh","instance":"db1:9100"},"startsAt":"2026-12-23T02:00:00Z","endsAt":"2026-12-23T03:30:00Z"}]}"#;
        let v = alerts_of(hook, at("04:00")).unwrap();
        assert_eq!((v[0].key.as_str(), v[0].severity, v[0].state), ("DiskFull", Severity::Critical, HealthState::Problem));
        assert_eq!((v[1].state, v[1].at), (HealthState::Ok, at("03:30")));
        // one that names no instance and no job does not refuse the others
        let v = alerts_of(r#"{"alerts":[{"status":"firing","labels":{"alertname":"Watchdog"}},{"status":"firing","labels":{"alertname":"PodDown","pod":"web-1","namespace":"shop"}}]}"#, at("04:00")).unwrap();
        assert_eq!(v.iter().map(|r| r.asset.as_str()).collect::<Vec<_>>(), ["(no instance)", "web-1"]);
        let jsonl = "{\"key\":\"backup\",\"asset\":\"nas\",\"state\":\"problem\"}\n\n{\"key\":\"backup\",\"asset\":\"nas\",\"state\":\"ok\",\"at\":\"2026-12-23T05:00:00Z\"}";
        let v = alerts_of(jsonl, at("04:00")).unwrap();
        assert_eq!((v.len(), v[0].at, v[0].severity), (2, at("04:00"), Severity::Warning));
        assert!(alerts_of("{\"key\":1}", at("04:00")).is_err());
    }
}
