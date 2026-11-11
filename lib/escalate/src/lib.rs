//! # probl-lib-escalate — the problem lifecycle.
//!
//! moved from moni (moni-lib-engine-escalate) on 2026-11-11, unchanged;
//! moni re-exports it.
//!
//! A transition into `Problem` opens a problem; acknowledge and
//! resolve walk it closed. Escalation is time-based over the OPEN
//! problem (pure — the caller supplies "now"): after each configured
//! delay without an ack, the next level fires.
//!
//! Problems are GROUPED with the fleet's one correlator (msgh,
//! [`correlate_problems`]): across triggers and assets, by the family's
//! correlation rules, root/symptom over the register's depends_on edges.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use probl_lib_core::{AssetRow, HealthState, MaintenanceWindow, Problem, Transition};
use msgh_lib::correlate::{Correlated, Event, RuleSet, Topology};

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
pub fn acknowledge(open: &mut [Problem], trigger_id: &str, asset: &str, at: DateTime<Utc>) -> bool {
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

/// Which escalation level (0-based) an open, unacknowledged problem
/// has reached at `now`, given the per-level delays in seconds.
/// Acked or resolved problems never escalate further.
pub fn escalation_level(p: &Problem, delays_secs: &[i64], now: DateTime<Utc>) -> usize {
    if p.acknowledged_at.is_some() || p.resolved_at.is_some() || p.suppressed.is_some() {
        return 0;
    }
    let age = (now - p.opened_at).num_seconds();
    let mut level = 0;
    let mut cum = 0;
    for d in delays_secs {
        cum += d;
        if age >= cum {
            level += 1;
        } else {
            break;
        }
    }
    level
}

/// Topology root-cause suppression (the Dynatrace lesson, from
/// discovery instead of inference): a problem whose asset has an
/// UPSTREAM asset (transitively, via the register's depends_on edges)
/// with its own open unsuppressed problem is marked
/// `topology:<upstream>` — one root cause, one page.
pub fn suppress_by_topology(open: &mut [Problem], assets: &[AssetRow]) {
    use std::collections::{BTreeMap, BTreeSet};
    let up: BTreeMap<&str, &[String]> =
        assets.iter().map(|a| (a.identity.as_str(), a.depends_on.as_slice())).collect();
    let problematic: BTreeSet<String> = open
        .iter()
        .filter(|p| p.resolved_at.is_none() && p.suppressed.is_none())
        .map(|p| p.asset.clone())
        .collect();

    // transitive upstream walk with a visited set (cycle-safe)
    let root_of = |start: &str| -> Option<String> {
        let mut stack: Vec<&str> = up.get(start).map(|d| d.iter().map(String::as_str).collect()).unwrap_or_default();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let Some(u) = stack.pop() {
            if !seen.insert(u) {
                continue;
            }
            if problematic.contains(u) {
                return Some(u.to_string());
            }
            if let Some(next) = up.get(u) {
                stack.extend(next.iter().map(String::as_str));
            }
        }
        None
    };

    for p in open.iter_mut() {
        if p.resolved_at.is_some() || p.suppressed.is_some() {
            continue;
        }
        if let Some(root) = root_of(&p.asset) {
            p.suppressed = Some(format!("topology:{root}"));
        }
    }
}

/// Maintenance suppression: problems OPENED while a window covering
/// their asset is active are marked `maintenance:<window>` — tracked,
/// never paged.
pub fn apply_maintenance(open: &mut [Problem], windows: &[MaintenanceWindow]) {
    for p in open.iter_mut() {
        if p.suppressed.is_some() || p.resolved_at.is_some() {
            continue;
        }
        if let Some(w) = windows.iter().find(|w| w.active_for(&p.asset, p.opened_at)) {
            p.suppressed = Some(format!("maintenance:{}", w.id));
        }
    }
}

/// The rules moni correlates by when none are configured: every problem
/// on an asset within ten minutes of the last one, and the problems of the
/// assets that depend on it, are one group.
pub const DEFAULT_CORRELATION: &str = "rules:\n  - name: asset\n    key: [asset]\n    asset: asset\n    window: 10m\n";

/// A problem's id as a correlation member: `<trigger>@<asset>@<opened_at>`.
pub fn problem_event_id(p: &Problem) -> String {
    format!("{}@{}@{}", p.trigger_id, p.asset, p.opened_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// A problem as a correlation event, at its opening: attributes
/// `trigger`, `asset`, `severity`, `state` (open | resolved) and
/// `suppressed` when it is quiet.
pub fn problem_event(p: &Problem) -> Event {
    let sev = serde_json::to_value(p.severity).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let mut e = Event::new(problem_event_id(p), p.opened_at)
        .attr("trigger", p.trigger_id.clone())
        .attr("asset", p.asset.clone())
        .attr("severity", sev)
        .attr("state", if p.resolved_at.is_some() { "resolved" } else { "open" });
    if let Some(s) = &p.suppressed {
        e = e.attr("suppressed", s.clone());
    }
    e
}

/// The register's depends_on edges as the correlator's topology.
pub fn topology_of(assets: &[AssetRow]) -> Topology {
    Topology::new(assets.iter().map(|a| (a.identity.clone(), a.depends_on.clone())))
}

/// GROUP THE PROBLEMS (moni L13): correlate them with the rules over the
/// register's topology, `now` closing the windows that passed; every
/// problem's `group` names its correlated event. Returns the correlated
/// events (merged ones included, marked `merged_into`).
pub fn correlate_problems(problems: &mut [Problem], rules: &RuleSet, assets: &[AssetRow], now: DateTime<Utc>) -> Vec<Correlated> {
    let events: Vec<Event> = problems.iter().map(problem_event).collect();
    let groups = msgh_lib::correlate::correlate_with(&events, rules, &topology_of(assets), Some(now));
    let member = msgh_lib::correlate::membership(&groups);
    for p in problems.iter_mut() {
        p.group = member.get(&problem_event_id(p)).cloned();
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use probl_lib_core::Severity;

    fn ts(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn tr(at: &str, to: HealthState) -> Transition {
        Transition {
            trigger_id: "t1".into(),
            asset: "a1".into(),
            from: HealthState::Ok,
            to,
            at: ts(at),
            severity: Severity::Critical,
        }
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
    fn topology_suppression_finds_the_transitive_root() {
        // core-switch <- rack-switch <- storage-array; problems on all 3
        let assets = vec![
            AssetRow { identity: "net#core".into(), kind: "network/switch".into(), labels: Default::default(), depends_on: vec![] },
            AssetRow { identity: "net#rack".into(), kind: "network/switch".into(), labels: Default::default(), depends_on: vec!["net#core".into()] },
            AssetRow { identity: "stor#fas1".into(), kind: "storage/array".into(), labels: Default::default(), depends_on: vec!["net#rack".into()] },
        ];
        let mut open = Vec::new();
        for a in ["net#core", "net#rack", "stor#fas1"] {
            let mut t = tr("2026-08-15T00:00:00Z", HealthState::Problem);
            t.asset = a.into();
            apply_transition(&mut open, &t);
        }
        suppress_by_topology(&mut open, &assets);
        let by = |a: &str| open.iter().find(|p| p.asset == a).unwrap();
        assert!(by("net#core").suppressed.is_none(), "the root pages");
        assert_eq!(by("net#rack").suppressed.as_deref(), Some("topology:net#core"));
        // stor's suppression names AN upstream problem (rack or core — both true roots upstream)
        assert!(by("stor#fas1").suppressed.as_deref().unwrap().starts_with("topology:net#"));
    }

    #[test]
    fn maintenance_window_suppresses_only_covered_opens() {
        let windows = vec![MaintenanceWindow {
            id: "patch-night".into(),
            asset_prefix: "stor#".into(),
            from: ts("2026-08-15T00:00:00Z"),
            to: ts("2026-08-15T02:00:00Z"),
        }];
        let mut open = Vec::new();
        let mut t1 = tr("2026-08-15T01:00:00Z", HealthState::Problem);
        t1.asset = "stor#fas1".into();
        apply_transition(&mut open, &t1);
        let mut t2 = tr("2026-08-15T03:00:00Z", HealthState::Problem);
        t2.trigger_id = "t2".into();
        t2.asset = "stor#fas2".into();
        apply_transition(&mut open, &t2);
        apply_maintenance(&mut open, &windows);
        assert_eq!(open[0].suppressed.as_deref(), Some("maintenance:patch-night"));
        assert!(open[1].suppressed.is_none(), "opened after the window");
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

    #[test]
    fn resolution_stops_escalation_too() {
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:00:00Z", HealthState::Problem));
        apply_transition(&mut open, &tr("2026-08-15T00:06:00Z", HealthState::Ok));
        assert_eq!(escalation_level(&open[0], &[300], ts("2026-08-15T00:10:00Z")), 0);
    }

    #[test]
    fn resolved_and_suppressed_problems_are_not_topology_roots_nor_targets() {
        let assets = vec![
            AssetRow { identity: "up".into(), kind: "network/switch".into(), labels: Default::default(), depends_on: vec![] },
            AssetRow { identity: "down".into(), kind: "storage/array".into(), labels: Default::default(), depends_on: vec!["up".into()] },
        ];
        // upstream problem RESOLVED -> downstream must NOT be suppressed
        let mut open = Vec::new();
        let mut t_up = tr("2026-08-15T00:00:00Z", HealthState::Problem);
        t_up.asset = "up".into();
        apply_transition(&mut open, &t_up);
        let mut t_res = tr("2026-08-15T00:01:00Z", HealthState::Ok);
        t_res.asset = "up".into();
        apply_transition(&mut open, &t_res);
        let mut t_down = tr("2026-08-15T00:02:00Z", HealthState::Problem);
        t_down.trigger_id = "t2".into();
        t_down.asset = "down".into();
        apply_transition(&mut open, &t_down);
        suppress_by_topology(&mut open, &assets);
        let down = open.iter().find(|p| p.asset == "down").unwrap();
        assert!(down.suppressed.is_none(), "a resolved upstream is not a root cause");

        // an already-resolved downstream problem is never marked
        let up2 = open.iter().find(|p| p.asset == "up").unwrap();
        assert!(up2.suppressed.is_none());

        // and with a LIVE upstream root, a RESOLVED downstream problem
        // still must not be decorated (the skip guard is a disjunction)
        let mut open3 = Vec::new();
        let mut live_up = tr("2026-08-15T01:00:00Z", HealthState::Problem);
        live_up.asset = "up".into();
        apply_transition(&mut open3, &live_up);
        let mut d_open = tr("2026-08-15T01:01:00Z", HealthState::Problem);
        d_open.trigger_id = "t3".into();
        d_open.asset = "down".into();
        apply_transition(&mut open3, &d_open);
        let mut d_res = tr("2026-08-15T01:02:00Z", HealthState::Ok);
        d_res.trigger_id = "t3".into();
        d_res.asset = "down".into();
        apply_transition(&mut open3, &d_res);
        suppress_by_topology(&mut open3, &assets);
        let down3 = open3.iter().find(|p| p.asset == "down").unwrap();
        assert!(down3.suppressed.is_none(), "resolved stays undecorated even under a live root");
    }

    #[test]
    fn maintenance_skips_already_suppressed_and_resolved() {
        let windows = vec![MaintenanceWindow {
            id: "w".into(),
            asset_prefix: "a".into(),
            from: ts("2026-08-15T00:00:00Z"),
            to: ts("2026-08-15T02:00:00Z"),
        }];
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:30:00Z", HealthState::Problem));
        open[0].suppressed = Some("topology:x".into());
        apply_maintenance(&mut open, &windows);
        assert_eq!(open[0].suppressed.as_deref(), Some("topology:x"), "existing suppression wins");

        let mut open2 = Vec::new();
        apply_transition(&mut open2, &tr("2026-08-15T00:30:00Z", HealthState::Problem));
        apply_transition(&mut open2, &tr("2026-08-15T00:40:00Z", HealthState::Ok));
        apply_maintenance(&mut open2, &windows);
        assert!(open2[0].suppressed.is_none(), "resolved problems are left alone");
    }

    #[test]
    fn escalation_walks_levels_and_ack_stops_it() {
        let mut open = Vec::new();
        apply_transition(&mut open, &tr("2026-08-15T00:00:00Z", HealthState::Problem));
        let delays = [300, 600]; // level 1 after 5 min, level 2 after 15 min total
        assert_eq!(escalation_level(&open[0], &delays, ts("2026-08-15T00:04:00Z")), 0);
        assert_eq!(escalation_level(&open[0], &delays, ts("2026-08-15T00:05:00Z")), 1);
        assert_eq!(escalation_level(&open[0], &delays, ts("2026-08-15T00:14:59Z")), 1);
        assert_eq!(escalation_level(&open[0], &delays, ts("2026-08-15T00:15:00Z")), 2);
        acknowledge(&mut open, "t1", "a1", ts("2026-08-15T00:16:00Z"));
        assert_eq!(escalation_level(&open[0], &delays, ts("2026-08-15T00:20:00Z")), 0);
    }

    fn opened(trigger: &str, asset: &str, at: &str) -> Transition {
        Transition { trigger_id: trigger.into(), asset: asset.into(), from: HealthState::Ok, to: HealthState::Problem, at: ts(at), severity: Severity::Critical }
    }

    fn row(id: &str, up: &[&str]) -> AssetRow {
        AssetRow { identity: id.into(), kind: "host".into(), labels: Default::default(), depends_on: up.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn problems_group_across_triggers_and_dependent_assets() {
        let rules = RuleSet::from_yaml(DEFAULT_CORRELATION).unwrap();
        let mut open = Vec::new();
        // the switch fails; a minute later the web host behind it, twice
        apply_transition(&mut open, &opened("ping", "net#sw1", "2026-11-04T10:00:00Z"));
        apply_transition(&mut open, &opened("http", "host#web1", "2026-11-04T10:01:00Z"));
        apply_transition(&mut open, &opened("disk", "host#web1", "2026-11-04T10:02:00Z"));
        // two triggers on an unrelated host: their own group
        apply_transition(&mut open, &opened("cpu", "host#db9", "2026-11-04T10:03:00Z"));
        apply_transition(&mut open, &opened("mem", "host#db9", "2026-11-04T10:04:00Z"));
        let assets = [row("net#sw1", &[]), row("host#web1", &["net#sw1"]), row("host#db9", &[])];
        let groups = correlate_problems(&mut open, &rules, &assets, ts("2026-11-04T10:05:00Z"));
        assert_eq!(groups.len(), 2, "{groups:#?}");
        let sw = &groups[0];
        assert_eq!(sw.count, 3);
        assert_eq!(sw.root.as_deref(), Some("net#sw1"));
        assert_eq!(sw.symptoms, ["host#web1"]);
        assert_eq!(open[0].group.as_deref(), Some(sw.id.as_str()));
        assert_eq!(open[1].group, open[0].group);
        assert_eq!(open[2].group, open[0].group);
        assert_eq!(open[3].group, open[4].group);
        assert_ne!(open[3].group, open[0].group);
        assert_eq!(groups[1].members.len(), 2);

        // later: a new failure of the switch after the window — a new group;
        // the old ones are closed
        let mut later = open.clone();
        later.push(Problem { opened_at: ts("2026-11-04T11:00:00Z"), resolved_at: None, group: None, ..open[0].clone() });
        let g2 = correlate_problems(&mut later, &rules, &assets, ts("2026-11-04T11:01:00Z"));
        assert_eq!(g2.len(), 3);
        assert_eq!(g2[0].state, msgh_lib::CorrState::Closed);
        assert_eq!(g2[2].state, msgh_lib::CorrState::Open);
        assert_ne!(later.last().unwrap().group, later[0].group);
        // the same input, the same groups (deterministic)
        let mut again = later.clone();
        assert_eq!(correlate_problems(&mut again, &rules, &assets, ts("2026-11-04T11:01:00Z")), g2);
    }

    #[test]
    fn a_problem_is_an_event() {
        let mut open = Vec::new();
        apply_transition(&mut open, &opened("ping", "net#sw1", "2026-11-04T10:00:00Z"));
        open[0].suppressed = Some("topology:x".into());
        let e = problem_event(&open[0]);
        assert_eq!(e.id, "ping@net#sw1@2026-11-04T10:00:00Z");
        assert_eq!(e.attrs["trigger"], "ping");
        assert_eq!(e.attrs["asset"], "net#sw1");
        assert_eq!(e.attrs["severity"], "critical");
        assert_eq!(e.attrs["state"], "open");
        assert_eq!(e.attrs["suppressed"], "topology:x");
    }
}
