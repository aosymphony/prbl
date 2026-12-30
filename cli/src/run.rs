//! What each command does.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use chrono::{DateTime, Duration, Utc};
use prbl_lib_core::{HealthState, Severity};
use prbl_lib_store::{alerts_of, raise, recurring, trend, Entry, Filter, Outcome, ProblemStore, Raise};
use serde_json::{json, Value};

use crate::read::{self, Occurrence, Scope};
use crate::{msg, say, Cli, Fail, ListCmd, RaiseCmd, ShowCmd, Top};

type Res = Result<ExitCode, Fail>;

/// The largest file a raise reads.
const FILE_MAX: u64 = 16 << 20;

fn store_fail(e: String) -> Fail {
    Fail(3, msg(1001, &[("reason", &e)]))
}
fn refused(e: impl AsRef<str>) -> Fail {
    Fail(3, msg(1005, &[("reason", e.as_ref())]))
}

/// The data root (`AO_DATA`, else ao.env's, else the default).
fn data() -> PathBuf {
    command_spec::access_token::ao_data_here()
}

/// A source or scope given as a filter: empty, or a name.
fn filter_name(flag: &str, v: &str) -> Result<(), Fail> {
    if v.is_empty() || read::is_name(v) {
        Ok(())
    } else {
        Err(refused(format!("--{flag}: a name of lowercase letters, digits, -, _ and . (at most 63)")))
    }
}

/// The stores the filters name.
fn stores(source: &str, scope: &str) -> Result<Vec<Scope>, Fail> {
    filter_name("source", source)?;
    filter_name("scope", scope)?;
    read::stores(&data(), source, scope).map_err(store_fail)
}

/// The occurrences of these stores; a store that does not read is said and left out.
fn occurrences(stores: &[Scope]) -> (Vec<Occurrence>, Vec<String>) {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    for sc in stores {
        match read::occurrences(sc) {
            Ok(v) => out.extend(v),
            Err(e) => {
                say(1010, &[("store", &format!("{}/{}", sc.source, sc.scope)), ("reason", &e)]);
                unread.push(format!("{}/{}", sc.source, sc.scope));
            }
        }
    }
    out.sort_by(|a, b| a.problem.resolved_at.is_some().cmp(&b.problem.resolved_at.is_some()).then(b.problem.opened_at.cmp(&a.problem.opened_at)).then(a.source.cmp(&b.source)).then(a.problem.key.cmp(&b.problem.key)).then(a.problem.asset.cmp(&b.problem.asset)));
    (out, unread)
}

fn print(as_json: bool, v: &Value, text: &str) {
    if as_json {
        println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    } else if !text.is_empty() {
        println!("{}", text.trim_end());
    }
}

fn cell(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        o => o.to_string(),
    }
}

fn when(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// A table: each column as wide as its widest cell.
fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let w: Vec<usize> = (0..head.len()).map(|i| rows.iter().map(|r| r[i].chars().count()).chain([head[i].len()]).max().unwrap_or(0)).collect();
    let line = |r: &[String]| r.iter().zip(&w).map(|(c, w)| format!("{c:<w$}")).collect::<Vec<_>>().join("  ").trim_end().to_string();
    let mut out = vec![line(&head.iter().map(|h| h.to_string()).collect::<Vec<_>>())];
    out.extend(rows.iter().map(|r| line(r)));
    out.join("\n")
}

fn occurrence_table(rows: &[Value]) -> String {
    let cells: Vec<Vec<String>> = rows.iter().map(|r| ["source", "scope", "key", "asset", "severity", "state", "opened_at", "resolved_at", "group"].iter().map(|k| cell(r, k)).collect()).collect();
    table(&["SOURCE", "SCOPE", "KEY", "ASSET", "SEVERITY", "STATE", "OPENED", "RESOLVED", "GROUP"], &cells)
}

pub fn run(cli: Cli) -> Res {
    match cli.command {
        Top::List { cmd: ListCmd::Occurrences { source, scope, state, severity, group, json } } => list_occurrences(&source, &scope, &state, &severity, &group, json),
        Top::List { cmd: ListCmd::Groups { source, scope, json } } => list_groups(&source, &scope, json),
        Top::List { cmd: ListCmd::Recurring { days, min, source, json } } => list_recurring(days, min, &source, json),
        Top::Show { cmd: ShowCmd::Occurrence { source, key, asset, scope, json } } => show_occurrence(&source, &key, &asset, &scope, json),
        Top::Show { cmd: ShowCmd::Group { group, source, json } } => show_group(&group, &source, json),
        Top::Show { cmd: ShowCmd::Ledger { source, scope, key, asset, since, json } } => show_ledger(&source, &scope, &key, &asset, &since, json),
        Top::Raise { cmd: RaiseCmd::Occurrence { source, key, asset, severity, state, scope, dry_run, json } } => raise_one(&source, &scope, &key, &asset, &severity, &state, dry_run, json),
        Top::Raise { cmd: RaiseCmd::Occurrences { source, file, scope, dry_run, json } } => raise_file(&source, &scope, &file, dry_run, json),
    }
}

// ── the reads ────────────────────────────────────────────────────────────

fn list_occurrences(source: &str, scope: &str, state: &str, severity: &str, group: &str, j: bool) -> Res {
    let st = stores(source, scope)?;
    let (all, unread) = occurrences(&st);
    let rows: Vec<Value> = all.iter().filter(|o| o.hit(state, severity, group)).map(Occurrence::row).collect();
    let sources: BTreeSet<&str> = st.iter().map(|s| s.source.as_str()).collect();
    let text = format!("{}\n{} occurrence(s)", occurrence_table(&rows), rows.len());
    print(j, &json!({ "store": read::tree(&data()), "sources": sources, "unread": unread, "state": state, "count": rows.len(), "occurrences": rows }), &text);
    Ok(ExitCode::SUCCESS)
}

/// The groups of these stores; a store that does not read is said and left out.
fn groups(stores: &[Scope]) -> (Vec<Value>, Vec<String>) {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    for sc in stores {
        match read::groups(sc) {
            Ok(v) => out.extend(v),
            Err(e) => {
                say(1010, &[("store", &format!("{}/{}", sc.source, sc.scope)), ("reason", &e)]);
                unread.push(format!("{}/{}", sc.source, sc.scope));
            }
        }
    }
    (out, unread)
}

fn list_groups(source: &str, scope: &str, j: bool) -> Res {
    let (rows, unread) = groups(&stores(source, scope)?);
    let cells: Vec<Vec<String>> = rows.iter().map(|g| vec![cell(g, "source"), cell(g, "scope"), cell(g, "id"), cell(g, "rule"), cell(g, "state"), cell(g, "count"), g["occurrences"].as_array().map_or(0, Vec::len).to_string(), cell(g, "root"), cell(g, "first_seen"), cell(g, "last_seen")]).collect();
    let text = format!("{}\n{} group(s)", table(&["SOURCE", "SCOPE", "GROUP", "RULE", "STATE", "EVENTS", "OPEN", "ROOT", "FIRST", "LAST"], &cells), rows.len());
    print(j, &json!({ "unread": unread, "count": rows.len(), "groups": rows }), &text);
    Ok(ExitCode::SUCCESS)
}

fn show_group(group: &str, source: &str, j: bool) -> Res {
    let (all, _) = groups(&stores(source, "")?);
    let Some(g) = all.into_iter().find(|g| g["id"].as_str() == Some(group)) else {
        return Err(Fail(3, msg(1004, &[("group", group)])));
    };
    let key = g["key"].as_object().map(|m| m.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default())).collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let mut t = vec![format!("{} — {}/{}", cell(&g, "id"), cell(&g, "source"), cell(&g, "scope"))];
    for (k, v) in [("rule", cell(&g, "rule")), ("key", key), ("state", cell(&g, "state")), ("events", cell(&g, "count")), ("first", cell(&g, "first_seen")), ("last", cell(&g, "last_seen")), ("window", cell(&g, "window")), ("root", cell(&g, "root"))] {
        if !v.is_empty() && v != "-" {
            t.push(format!("  {k:<8} {v}"));
        }
    }
    if let Some(s) = g["symptoms"].as_array().filter(|s| !s.is_empty()) {
        t.push(format!("  {:<8} {}", "symptoms", s.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")));
    }
    let occ = g["occurrences"].as_array().cloned().unwrap_or_default();
    t.push(format!("  {} open occurrence(s)", occ.len()));
    if !occ.is_empty() {
        t.push(occurrence_table(&occ));
    }
    print(j, &g, &t.join("\n"));
    Ok(ExitCode::SUCCESS)
}

fn entry_row(sc: &Scope, e: &Entry) -> Value {
    let mut v = json!(e);
    v["source"] = json!(sc.source);
    v["scope"] = json!(sc.scope);
    // the ledger's `trigger` is the occurrence's key
    v["key"] = json!(e.trigger);
    v
}

fn ledger_table(rows: &[Value]) -> String {
    let cells: Vec<Vec<String>> = rows.iter().map(|r| ["at", "source", "scope", "kind", "key", "asset", "by", "severity", "text"].iter().map(|k| cell(r, k)).collect()).collect();
    table(&["AT", "SOURCE", "SCOPE", "KIND", "KEY", "ASSET", "BY", "SEVERITY", "TEXT"], &cells)
}

/// The entries of these stores the filter keeps, the oldest first.
fn ledger(stores: &[Scope], f: &Filter) -> Vec<Value> {
    let mut all: Vec<(DateTime<Utc>, Value)> = stores.iter().flat_map(|sc| sc.store.read(f).into_iter().map(move |e| (e.at, entry_row(sc, &e)))).collect();
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, v)| v).collect()
}

fn show_ledger(source: &str, scope: &str, key: &str, asset: &str, since: &str, j: bool) -> Res {
    let since = match since.trim() {
        "" => None,
        s => Some(read::moment(s).ok_or_else(|| Fail(3, msg(1011, &[("since", s)])))?),
    };
    let rows = ledger(&stores(source, scope)?, &Filter { trigger: key.into(), asset: asset.into(), since });
    let text = format!("{}\n{} entr{}", ledger_table(&rows), rows.len(), if rows.len() == 1 { "y" } else { "ies" });
    print(j, &json!({ "since": since, "count": rows.len(), "entries": rows }), &text);
    Ok(ExitCode::SUCCESS)
}

fn show_occurrence(source: &str, key: &str, asset: &str, scope: &str, j: bool) -> Res {
    if source.is_empty() {
        return Err(refused("--source: the source that raised the occurrence"));
    }
    let st = stores(source, scope)?;
    let (all, _) = occurrences(&st);
    let mine: Vec<&Occurrence> = all.iter().filter(|o| o.problem.key == key && (asset.is_empty() || o.problem.asset == asset)).collect();
    let assets: BTreeSet<&str> = mine.iter().map(|o| o.problem.asset.as_str()).collect();
    let Some(first) = mine.first() else {
        return Err(Fail(3, msg(1002, &[("source", source), ("key", key), ("asset", if asset.is_empty() { "any asset" } else { asset })])));
    };
    if assets.len() > 1 {
        return Err(Fail(3, msg(1003, &[("source", source), ("key", key), ("count", &assets.len().to_string()), ("assets", &assets.into_iter().collect::<Vec<_>>().join(", "))])));
    }
    // `occurrences` sorts the open one first, then the newest: the first is the one shown
    let asset = first.problem.asset.clone();
    let entries = ledger(&st, &Filter { trigger: key.into(), asset: asset.clone(), since: None });
    let openings = entries.iter().filter(|e| e["kind"] == "opened").count().max(mine.len());
    let mut v = first.row();
    v["earlier"] = json!(mine[1..].iter().map(|o| o.row()).collect::<Vec<_>>());
    v["openings"] = json!(openings);
    v["ledger"] = json!(entries);
    let p = &first.problem;
    let mut t = vec![format!("{}/{} on {} — {} ({})", source, key, asset, first.state(), read::severity_str(p.severity)), format!("  scope         {}", first.scope), format!("  opened        {}", when(p.opened_at))];
    for (k, x) in [("acknowledged", p.acknowledged_at.map(when)), ("resolved", p.resolved_at.map(when)), ("suppressed", p.suppressed.clone()), ("group", p.group.clone())] {
        if let Some(x) = x {
            t.push(format!("  {k:<13} {x}"));
        }
    }
    t.push(format!("  openings      {openings}"));
    if mine.len() > 1 {
        t.push(format!("  {} earlier occurrence(s)", mine.len() - 1));
        t.push(occurrence_table(&mine[1..].iter().map(|o| o.row()).collect::<Vec<_>>()));
    }
    let n = v["ledger"].as_array().map_or(0, Vec::len);
    t.push(format!("  {n} ledger entr{}", if n == 1 { "y" } else { "ies" }));
    if n > 0 {
        t.push(ledger_table(v["ledger"].as_array().map(Vec::as_slice).unwrap_or_default()));
    }
    print(j, &v, &t.join("\n"));
    Ok(ExitCode::SUCCESS)
}

/// ONE LEDGER PER SOURCE: the entries of its scopes together, the oldest
/// first — a key resolved in one scope and opened in another is a reopening.
fn ledgers_by_source(scopes: impl Iterator<Item = (String, Vec<Entry>)>) -> Vec<(String, Vec<Entry>)> {
    let mut ledgers: Vec<(String, Vec<Entry>)> = Vec::new();
    for (source, entries) in scopes {
        match ledgers.iter_mut().find(|(s, _)| *s == source) {
            Some((_, all)) => all.extend(entries),
            None => ledgers.push((source, entries)),
        }
    }
    for (_, l) in &mut ledgers {
        l.sort_by_key(|e| e.at);
    }
    ledgers
}

fn list_recurring(days: u32, min: u32, source: &str, j: bool) -> Res {
    let st = stores(source, "")?;
    let since = Utc::now() - Duration::days(i64::from(days));
    let ledgers = ledgers_by_source(st.iter().map(|sc| (sc.source.clone(), sc.store.ledger())));
    let rows = recurring(&ledgers, since, min as usize);
    let cells: Vec<Vec<String>> = rows.iter().map(|r| vec![r.source.clone(), r.key.clone(), r.openings.to_string(), r.reopenings.to_string(), r.assets.join(","), when(r.first_seen), when(r.last_seen)]).collect();
    let text = format!("{}\n{} recurring in the last {days} day(s), opened at least {} time(s)", table(&["SOURCE", "KEY", "OPENINGS", "REOPENINGS", "ASSETS", "FIRST", "LAST"], &cells), rows.len(), min.max(1));
    print(j, &json!({ "since": since, "days": days, "min": min.max(1), "count": rows.len(), "recurring": rows, "trend": trend(&ledgers, since) }), &text);
    Ok(ExitCode::SUCCESS)
}

// ── raise ────────────────────────────────────────────────────────────────

fn outcome_str(o: Outcome) -> &'static str {
    match o {
        Outcome::Opened => "opened",
        Outcome::Resolved => "resolved",
        Outcome::Worsened => "worsened",
        Outcome::Unchanged => "unchanged",
    }
}

/// The store a raise writes is the source's scope: both are names.
fn raise_names(source: &str, scope: &str) -> Result<(), Fail> {
    for (flag, v) in [("source", source), ("scope", scope)] {
        if !read::is_name(v) {
            return Err(refused(format!("--{flag}: a name of lowercase letters, digits, -, _ and . (at most 63)")));
        }
    }
    Ok(())
}

/// What is open in a store now, read without making it.
fn open_now(source: &str, scope: &str) -> Result<Vec<prbl_lib_core::Problem>, Fail> {
    Ok(ProblemStore::at(read::tree(&data()).join(source).join(scope)).open().map_err(store_fail)?.map(|o| o.problems).unwrap_or_default())
}

fn why_unchanged(r: &Raise) -> &'static str {
    if r.state == HealthState::Problem {
        "it is open already"
    } else {
        "nothing is open to resolve"
    }
}

fn raised_row(r: &Raise, o: Outcome) -> Value {
    json!({ "key": r.key, "asset": r.asset, "severity": read::severity_str(r.severity), "state": if r.state == HealthState::Problem { "problem" } else { "ok" }, "at": r.at, "outcome": outcome_str(o) })
}

/// A raise as it may be written: a key and an asset, one line each.
fn judge(r: &Raise) -> Result<(), String> {
    for (what, v) in [("key", &r.key), ("asset", &r.asset)] {
        if v.trim().is_empty() {
            return Err(format!("no {what} — an occurrence needs a key and an asset"));
        }
        if v.chars().any(char::is_control) || v.len() > 512 {
            return Err(format!("the {what} is one line of at most 512 bytes"));
        }
    }
    if r.state == HealthState::Unknown {
        return Err("the state is problem or ok".into());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn raise_one(source: &str, scope: &str, key: &str, asset: &str, severity: &str, state: &str, dry: bool, j: bool) -> Res {
    let severity = match severity {
        "info" => Severity::Info,
        "critical" => Severity::Critical,
        _ => Severity::Warning,
    };
    let r = Raise { key: key.into(), asset: asset.into(), severity, state: if state == "problem" { HealthState::Problem } else { HealthState::Ok }, at: Utc::now() };
    judge(&r).map_err(refused)?;
    raise_names(source, scope)?;
    let outcome = if dry { read::plan(&open_now(source, scope)?, std::slice::from_ref(&r))[0] } else { raise(&ProblemStore::under(&data(), source, scope), source, &r).map_err(store_fail)? };
    let name = format!("{source}/{key}");
    match (dry, outcome) {
        (true, Outcome::Unchanged) => say(8120, &[("command", "aoex prbl raise occurrence"), ("summary", &format!("{name} on {asset} would stay as it is: {}", why_unchanged(&r)))]),
        (true, o) => say(8120, &[("command", "aoex prbl raise occurrence"), ("summary", &format!("{name} on {asset} would be {}", outcome_str(o)))]),
        (false, Outcome::Unchanged) => say(1007, &[("occurrence", &name), ("asset", asset), ("why", why_unchanged(&r))]),
        (false, o) => say(1006, &[("outcome", outcome_str(o)), ("occurrence", &name), ("asset", asset)]),
    }
    let mut v = raised_row(&r, outcome);
    v["source"] = json!(source);
    v["scope"] = json!(scope);
    v["dry_run"] = json!(dry);
    print(j, &v, "");
    Ok(ExitCode::SUCCESS)
}

/// The file's text; `-` is the input. Not more than [`FILE_MAX`].
fn file_text(file: &str) -> Result<String, String> {
    let mut text = String::new();
    if file == "-" {
        std::io::stdin().take(FILE_MAX + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    } else {
        let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
        if !f.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("not a file".into());
        }
        f.take(FILE_MAX + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    }
    if text.len() as u64 > FILE_MAX {
        return Err(format!("larger than {} MiB", FILE_MAX >> 20));
    }
    Ok(text)
}

fn raise_file(source: &str, scope: &str, file: &str, dry: bool, j: bool) -> Res {
    raise_names(source, scope)?;
    let bad = |reason: String| Fail(3, msg(1008, &[("file", file), ("reason", &reason)]));
    let raises = alerts_of(&file_text(file).map_err(bad)?, Utc::now()).map_err(bad)?;
    // the whole file or nothing of it: every state is judged before one is written
    for (i, r) in raises.iter().enumerate() {
        judge(r).map_err(|e| bad(format!("state {}: {e}", i + 1)))?;
    }
    let outcomes: Vec<Outcome> = if dry {
        read::plan(&open_now(source, scope)?, &raises)
    } else {
        let store = ProblemStore::under(&data(), source, scope);
        raises.iter().map(|r| raise(&store, source, r)).collect::<Result<_, _>>().map_err(store_fail)?
    };
    let count = |o: Outcome| outcomes.iter().filter(|x| **x == o).count().to_string();
    let (opened, resolved, unchanged) = (count(Outcome::Opened), count(Outcome::Resolved), count(Outcome::Unchanged));
    let unchanged = match outcomes.iter().filter(|o| **o == Outcome::Worsened).count() {
        0 => unchanged,
        n => format!("{unchanged} unchanged, {n} worsened"),
    };
    if dry {
        say(8120, &[("command", "aoex prbl raise occurrences"), ("summary", &format!("{file} into {source}/{scope}: {opened} would be opened, {resolved} resolved, {unchanged} would stay as they are"))]);
    } else {
        say(1009, &[("file", file), ("store", &format!("{source}/{scope}")), ("opened", &opened), ("resolved", &resolved), ("unchanged", &unchanged)]);
    }
    let rows: Vec<Value> = raises.iter().zip(&outcomes).map(|(r, o)| raised_row(r, *o)).collect();
    print(j, &json!({ "file": file, "source": source, "scope": scope, "count": rows.len(), "raised": rows, "dry_run": dry }), "");
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests: raise occurrences
    #[test]
    fn a_state_without_a_key_or_with_a_control_character_is_refused() {
        let r = |key: &str, asset: &str, state| Raise { key: key.into(), asset: asset.into(), severity: Severity::Warning, state, at: Utc::now() };
        assert!(judge(&r("copy", "nas1", HealthState::Problem)).is_ok());
        assert!(judge(&r(" ", "nas1", HealthState::Ok)).unwrap_err().starts_with("no key"));
        assert!(judge(&r("copy", "", HealthState::Ok)).unwrap_err().starts_with("no asset"));
        assert!(judge(&r("co\npy", "nas1", HealthState::Ok)).is_err());
        assert!(judge(&r("copy", "nas1", HealthState::Unknown)).is_err());
    }

    // tests: list occurrences
    #[test]
    fn the_catalog_has_every_message_the_command_emits() {
        for n in (1001..=1011).chain([8120]) {
            assert!(!msg(n, &[]).contains("(no text)"), "PRBL{n}");
        }
        assert!(msg(1004, &[("group", "g")]).starts_with("PRBL1004E "));
    }

    // tests: list recurring
    #[test]
    fn the_scopes_of_a_source_are_one_ledger_in_the_order_of_time() {
        use prbl_lib_store::Kind;
        let e = |kind, at: &str| Entry { at: at.parse().unwrap(), kind, trigger: "disk".into(), asset: "db1".into(), by: "moni".into(), severity: None, text: String::new() };
        let l = ledgers_by_source(
            [
                ("moni".to_string(), vec![e(Kind::Opened, "2026-12-10T10:00:00Z")]),
                ("wfen".to_string(), vec![e(Kind::Opened, "2026-12-05T10:00:00Z")]),
                ("moni".to_string(), vec![e(Kind::Opened, "2026-12-01T10:00:00Z"), e(Kind::Resolved, "2026-12-02T10:00:00Z")]),
            ]
            .into_iter(),
        );
        assert_eq!(l.iter().map(|(s, v)| (s.as_str(), v.len())).collect::<Vec<_>>(), [("moni", 3), ("wfen", 1)]);
        assert!(l[0].1.windows(2).all(|w| w[0].at <= w[1].at));
        let r = recurring(&l, "2026-11-01T00:00:00Z".parse().unwrap(), 2);
        assert_eq!((r.len(), r[0].openings, r[0].reopenings), (1, 2, 1), "the opening after the other scope's resolution is a reopening");
    }

    // tests: list groups
    #[test]
    fn a_table_is_as_wide_as_its_widest_cell() {
        assert_eq!(table(&["A", "LONG"], &[vec!["xyz".into(), "1".into()]]), "A    LONG\nxyz  1");
    }
}
