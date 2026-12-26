//! `aoex-prbl` end to end over a scratch data root: what is raised is
//! listed, shown, in the ledger and counted as recurring; a dry run writes
//! nothing; a file is the whole file or nothing of it.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

struct Estate {
    dir: tempfile::TempDir,
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

impl Estate {
    fn new() -> Estate {
        Estate { dir: tempfile::tempdir().unwrap() }
    }
    fn path(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }
    fn file(&self, name: &str, text: &str) -> String {
        std::fs::write(self.path(name), text).unwrap();
        self.path(name).display().to_string()
    }
    fn command(&self, args: &[&str]) -> Command {
        let d = self.dir.path();
        let mut c = Command::new(env!("CARGO_BIN_EXE_aoex-prbl"));
        c.args(args).env("AO_HOME", d.join("home")).env("AO_DATA", d.join("data")).env("AO_USER", "ada").env_remove("AO_OUTPUT").env_remove("AO_MODE").env_remove("AO_GENERATE");
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).stdin(Stdio::null()).output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        text(&o)
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", text(&o)))
    }
    /// The call is refused with exit 3 and this message.
    fn refused(&self, args: &[&str], id: &str) -> String {
        let o = self.run(args);
        assert_eq!(o.status.code(), Some(3), "{args:?}: {}", text(&o));
        assert!(text(&o).contains(id), "{args:?}: {}", text(&o));
        text(&o)
    }
    fn raise(&self, key: &str, asset: &str, state: &str) -> String {
        self.ok(&["raise", "occurrence", "--source", "backup", "--key", key, "--asset", asset, "--severity", "critical", "--state", state])
    }
}

// tests: raise occurrence, list occurrences
#[test]
fn a_raise_opens_once_resolves_and_is_listed() {
    let e = Estate::new();
    assert!(e.json(&["list", "occurrences", "--json", "true"])["occurrences"].as_array().unwrap().is_empty(), "an empty estate has none");
    let dry = e.ok(&["raise", "occurrence", "--source", "backup", "--key", "copy", "--asset", "nas1", "--state", "problem", "--dry-run", "true"]);
    assert!(dry.contains("PRBL8120I") && dry.contains("would be opened"), "{dry}");
    assert!(!e.path("data/state/prbl").exists(), "a dry run writes nothing");

    assert!(e.raise("copy", "nas1", "problem").contains("PRBL1006I opened backup/copy on nas1"));
    assert!(e.raise("copy", "nas1", "problem").contains("PRBL1007I"), "a second raise of an open one changes nothing");
    e.raise("copy", "nas2", "problem");
    let l = e.json(&["list", "occurrences", "--json", "true"]);
    assert_eq!((l["count"].as_u64(), l["sources"][0].as_str()), (Some(2), Some("backup")));
    let o = &l["occurrences"][0];
    assert_eq!((o["source"].as_str(), o["scope"].as_str(), o["severity"].as_str(), o["state"].as_str()), (Some("backup"), Some("raised"), Some("critical"), Some("open")));

    let dry = e.ok(&["raise", "occurrence", "--source", "backup", "--key", "copy", "--asset", "nas1", "--state", "ok", "--dry-run", "true"]);
    assert!(dry.contains("would be resolved"), "{dry}");
    assert_eq!(e.json(&["list", "occurrences", "--json", "true"])["count"], 2, "the dry run resolved nothing");
    assert!(e.raise("copy", "nas1", "ok").contains("PRBL1006I resolved"));
    assert!(e.raise("copy", "nas1", "ok").contains("PRBL1007I"));

    assert_eq!(e.json(&["list", "occurrences", "--json", "true"])["count"], 1);
    assert_eq!(e.json(&["list", "occurrences", "--state", "resolved", "--json", "true"])["occurrences"][0]["asset"], "nas1");
    assert_eq!(e.json(&["list", "occurrences", "--state", "all", "--json", "true"])["count"], 2);
    assert_eq!(e.json(&["list", "occurrences", "--state", "all", "--severity", "info", "--json", "true"])["count"], 0);
    assert_eq!(e.json(&["list", "occurrences", "--source", "moni", "--state", "all", "--json", "true"])["count"], 0);
    let table = e.ok(&["list", "occurrences", "--state", "all"]);
    assert!(table.contains("SOURCE") && table.contains("2 occurrence(s)"), "{table}");
}

// tests: show occurrence, show ledger, list recurring
#[test]
fn an_occurrence_is_shown_with_its_ledger_and_counted_as_recurring() {
    let e = Estate::new();
    for state in ["problem", "ok", "problem"] {
        e.raise("copy", "nas1", state);
    }
    e.raise("copy", "nas2", "problem");
    e.raise("sync", "nas1", "problem");

    e.refused(&["show", "occurrence", "--source", "backup", "--key", "copy"], "PRBL1003E");
    e.refused(&["show", "occurrence", "--source", "backup", "--key", "none"], "PRBL1002E");
    let v = e.json(&["show", "occurrence", "--source", "backup", "--key", "copy", "--asset", "nas1", "--json", "true"]);
    assert_eq!((v["state"].as_str(), v["openings"].as_u64(), v["earlier"].as_array().unwrap().len(), v["ledger"].as_array().unwrap().len()), (Some("open"), Some(2), 1, 3));
    assert_eq!(v["ledger"][1]["kind"], "resolved");
    assert_eq!(v["ledger"][0]["by"], "backup");
    assert_eq!(e.json(&["show", "occurrence", "--source", "backup", "--key", "sync", "--json", "true"])["asset"], "nas1", "one asset needs no --asset");
    let lines = e.ok(&["show", "occurrence", "--source", "backup", "--key", "copy", "--asset", "nas1"]);
    assert!(lines.contains("backup/copy on nas1 — open (critical)") && lines.contains("3 ledger entries"), "{lines}");

    let l = e.json(&["show", "ledger", "--json", "true"]);
    assert_eq!(l["count"], 5);
    assert_eq!(e.json(&["show", "ledger", "--key", "copy", "--asset", "nas2", "--json", "true"])["count"], 1);
    assert_eq!(e.json(&["show", "ledger", "--since", "2199-01-01", "--json", "true"])["count"], 0);
    e.refused(&["show", "ledger", "--since", "yesterday"], "PRBL1011E");
    assert!(e.ok(&["show", "ledger", "--source", "backup"]).contains("5 entries"));

    let r = e.json(&["list", "recurring", "--json", "true"]);
    assert_eq!(r["count"], 1);
    let c = &r["recurring"][0];
    assert_eq!((c["key"].as_str(), c["openings"].as_u64(), c["reopenings"].as_u64(), c["assets"].as_array().unwrap().len()), (Some("copy"), Some(3), Some(1), 2));
    assert!(r["trend"]["backup/copy"].is_object());
    assert_eq!(e.json(&["list", "recurring", "--min", "1", "--json", "true"])["count"], 2);
    assert_eq!(e.json(&["list", "recurring", "--days", "0", "--min", "4", "--json", "true"])["count"], 0);
    assert!(e.ok(&["list", "recurring"]).contains("1 recurring"));
}

// tests: raise occurrences
#[test]
fn a_file_is_raised_whole_or_not_at_all() {
    let e = Estate::new();
    let hook = e.file("hook.json", r#"{"alerts":[
        {"status":"firing","labels":{"alertname":"DiskFull","instance":"db1:9100","severity":"critical"},"startsAt":"2026-12-23T03:00:00Z"},
        {"status":"firing","labels":{"alertname":"CpuHigh","instance":"db1:9100"},"startsAt":"2026-12-23T03:05:00Z"},
        {"status":"resolved","labels":{"alertname":"CpuHigh","instance":"db1:9100"},"startsAt":"2026-12-23T03:05:00Z","endsAt":"2026-12-23T03:30:00Z"}]}"#);
    let dry = e.ok(&["raise", "occurrences", "--source", "alertmanager", "--file", &hook, "--dry-run", "true"]);
    assert!(dry.contains("PRBL8120I") && dry.contains("2 would be opened, 1 resolved"), "{dry}");
    assert!(!e.path("data/state/prbl").exists());
    let v = e.json(&["raise", "occurrences", "--source", "alertmanager", "--file", &hook, "--json", "true"]);
    assert_eq!((v["count"].as_u64(), v["raised"][2]["outcome"].as_str(), v["dry_run"].as_bool()), (Some(3), Some("resolved"), Some(false)));
    let l = e.json(&["list", "occurrences", "--source", "alertmanager", "--state", "all", "--json", "true"]);
    assert_eq!(l["count"], 2);
    assert_eq!((l["occurrences"][0]["key"].as_str(), l["occurrences"][0]["opened_at"].as_str()), (Some("DiskFull"), Some("2026-12-23T03:00:00Z")));
    assert_eq!(l["occurrences"][1]["resolved_at"], "2026-12-23T03:30:00Z");

    // JSONL from the input; a second raise of the same file changes nothing
    let lines = "{\"key\":\"copy\",\"asset\":\"nas1\",\"severity\":\"info\",\"state\":\"problem\"}\n{\"key\":\"sync\",\"asset\":\"nas1\",\"state\":\"problem\",\"at\":\"2026-12-23T05:00:00Z\"}\n";
    for want in ["2 opened, 0 resolved, 0 unchanged", "0 opened, 0 resolved, 2 unchanged"] {
        use std::io::Write;
        let mut c = e.command(&["raise", "occurrences", "--source", "backup", "--scope", "nightly", "--file", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        assert!(o.status.success() && text(&o).contains("PRBL1009I") && text(&o).contains(want), "{}", text(&o));
    }
    assert_eq!(e.json(&["list", "occurrences", "--scope", "nightly", "--severity", "info", "--json", "true"])["count"], 1);

    // a fault names its line and nothing of the file is raised
    let bad = e.file("bad.jsonl", "{\"key\":\"new\",\"asset\":\"nas9\",\"state\":\"problem\"}\n{\"key\":\"\",\"asset\":\"nas9\",\"state\":\"problem\"}\n");
    let said = e.refused(&["raise", "occurrences", "--source", "backup", "--file", &bad], "PRBL1008E");
    assert!(said.contains("state 2") && said.contains("nothing was raised"), "{said}");
    let broken = e.file("broken.jsonl", "{\"key\":\"new\",\"asset\":\"nas9\",\"state\":\"problem\"}\nnot json\n");
    assert!(e.refused(&["raise", "occurrences", "--source", "backup", "--file", &broken], "PRBL1008E").contains("line 2"));
    e.refused(&["raise", "occurrences", "--source", "backup", "--file", &e.path("none.jsonl").display().to_string()], "PRBL1008E");
    assert_eq!(e.json(&["list", "occurrences", "--source", "backup", "--state", "all", "--json", "true"])["count"], 2, "no line of a refused file is there");
}

// tests: raise occurrence, list occurrences
#[test]
fn a_source_or_scope_that_is_no_name_is_refused_and_a_broken_store_is_left_out() {
    let e = Estate::new();
    for source in ["../x", "Backup", "a/b"] {
        e.refused(&["raise", "occurrence", "--source", source, "--key", "k", "--asset", "a", "--state", "problem"], "PRBL1005E");
        e.refused(&["list", "occurrences", "--source", source], "PRBL1005E");
    }
    e.refused(&["raise", "occurrence", "--source", "backup", "--scope", "..", "--key", "k", "--asset", "a", "--state", "problem"], "PRBL1005E");
    e.refused(&["raise", "occurrence", "--source", "backup", "--key", " ", "--asset", "a", "--state", "problem"], "PRBL1005E");
    assert!(!e.path("data/state").exists());
    assert_eq!(e.run(&["raise", "occurrence", "--source", "backup", "--key", "k", "--asset", "a", "--state", "broken"]).status.code(), Some(2));

    e.raise("copy", "nas1", "problem");
    std::fs::create_dir_all(e.path("data/state/prbl/moni/watch")).unwrap();
    std::fs::write(e.path("data/state/prbl/moni/watch/problems.json"), "{ not json").unwrap();
    let o = e.run(&["list", "occurrences", "--json", "true"]);
    assert!(o.status.success() && String::from_utf8_lossy(&o.stderr).contains("PRBL1010W moni/watch"), "{}", text(&o));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!((v["count"].as_u64(), v["unread"][0].as_str()), (Some(1), Some("moni/watch")));
}

// tests: list groups, show group
#[test]
fn the_groups_of_a_source_are_listed_and_shown_with_their_occurrences() {
    let e = Estate::new();
    std::fs::create_dir_all(e.path("data/state/prbl/moni/watch")).unwrap();
    std::fs::write(
        e.path("data/state/prbl/moni/watch/problems.json"),
        r#"{"problems":[
            {"trigger_id":"disk","asset":"db1","severity":"critical","opened_at":"2026-12-23T10:00:00Z","group":"same:disk@20261223T100000Z"},
            {"trigger_id":"disk","asset":"db2","severity":"critical","opened_at":"2026-12-23T10:01:00Z","group":"same:disk@20261223T100000Z","suppressed":"topology:db1"},
            {"trigger_id":"cpu","asset":"db1","severity":"warning","opened_at":"2026-12-23T10:02:00Z"}],
          "groups":[{"id":"same:disk@20261223T100000Z","rule":"same","key":{"trigger":"disk"},"count":2,"first_seen":"2026-12-23T10:00:00Z","last_seen":"2026-12-23T10:01:00Z","members":["disk@db1","disk@db2"],"root":"db1","symptoms":["db2"],"state":"open","window":"10m"}],
          "saved_at":"2026-12-23T10:03:00Z"}"#,
    )
    .unwrap();
    let g = e.json(&["list", "groups", "--json", "true"]);
    assert_eq!((g["count"].as_u64(), g["groups"][0]["rule"].as_str(), g["groups"][0]["occurrences"].as_array().unwrap().len()), (Some(1), Some("same"), 2));
    assert!(e.ok(&["list", "groups", "--source", "moni"]).contains("1 group(s)"));
    assert_eq!(e.json(&["list", "groups", "--source", "wfen", "--json", "true"])["count"], 0);

    let id = "same:disk@20261223T100000Z";
    let s = e.json(&["show", "group", "--group", id, "--json", "true"]);
    assert_eq!((s["root"].as_str(), s["source"].as_str(), s["occurrences"][1]["suppressed"].as_str()), (Some("db1"), Some("moni"), Some("topology:db1")));
    let lines = e.ok(&["show", "group", "--group", id]);
    assert!(lines.contains("symptoms db2") && lines.contains("2 open occurrence(s)"), "{lines}");
    e.refused(&["show", "group", "--group", "none"], "PRBL1004E");
    assert_eq!(e.json(&["list", "occurrences", "--group", id, "--json", "true"])["count"], 2);
    assert_eq!(e.json(&["show", "occurrence", "--source", "moni", "--key", "cpu", "--json", "true"])["openings"], 1, "an occurrence the ledger does not know is one opening");
}
