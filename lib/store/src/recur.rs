//! RECURRENCE — how often the same thing went wrong, from the ledger.
//!
//! - the fingerprint of an occurrence is its source and key (the trigger,
//!   the card, the alert name): the same fingerprint on several assets is
//!   one recurring thing;
//! - [`recurring`] counts the openings per fingerprint in a window, with
//!   the assets, the first and last seen, and how often one opened again
//!   after it had been resolved (a reopening);
//! - [`trend`] counts the openings per fingerprint and day: the input of a
//!   problem candidate.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::{Entry, Kind};

/// One recurring thing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recurring {
    pub source: String,
    pub key: String,
    pub openings: usize,
    /// openings of a key on an asset where it had been resolved before
    pub reopenings: usize,
    pub assets: Vec<String>,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
}

/// The fingerprints opened at least `min` times since `since`, the most
/// frequent first. `ledgers`: each source with its entries.
pub fn recurring(ledgers: &[(String, Vec<Entry>)], since: DateTime<Utc>, min: usize) -> Vec<Recurring> {
    let mut out = Vec::new();
    for (source, entries) in ledgers {
        let mut by: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
        let mut resolved: BTreeSet<(&str, &str)> = BTreeSet::new();
        let mut reopened: BTreeMap<&str, usize> = BTreeMap::new();
        for e in entries {
            match e.kind {
                Kind::Resolved => {
                    resolved.insert((&e.trigger, &e.asset));
                }
                Kind::Opened => {
                    if e.at >= since {
                        by.entry(&e.trigger).or_default().push(e);
                        if resolved.contains(&(e.trigger.as_str(), e.asset.as_str())) {
                            *reopened.entry(&e.trigger).or_default() += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        for (key, opened) in by {
            if opened.len() < min.max(1) {
                continue;
            }
            let assets: BTreeSet<String> = opened.iter().map(|e| e.asset.clone()).collect();
            out.push(Recurring {
                source: source.clone(),
                key: key.to_string(),
                openings: opened.len(),
                reopenings: reopened.get(key).copied().unwrap_or(0),
                assets: assets.into_iter().collect(),
                first_seen: opened.iter().map(|e| e.at).min().expect("one"),
                last_seen: opened.iter().map(|e| e.at).max().expect("one"),
            });
        }
    }
    out.sort_by(|a, b| b.openings.cmp(&a.openings).then(b.last_seen.cmp(&a.last_seen)).then(a.key.cmp(&b.key)));
    out
}

/// Openings per fingerprint (`source/key`) and day since `since`.
pub fn trend(ledgers: &[(String, Vec<Entry>)], since: DateTime<Utc>) -> BTreeMap<String, BTreeMap<String, usize>> {
    let mut out: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for (source, entries) in ledgers {
        for e in entries.iter().filter(|e| e.kind == Kind::Opened && e.at >= since) {
            *out.entry(format!("{source}/{}", e.trigger)).or_default().entry(e.at.format("%Y-%m-%d").to_string()).or_default() += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(kind: Kind, key: &str, asset: &str, at: &str) -> Entry {
        Entry { at: at.parse().unwrap(), kind, trigger: key.into(), asset: asset.into(), by: "moni".into(), severity: None, text: String::new() }
    }

    #[test]
    fn openings_are_counted_per_fingerprint_with_their_reopenings() {
        let l = vec![
            e(Kind::Opened, "disk", "db1", "2026-12-01T10:00:00Z"),
            e(Kind::Resolved, "disk", "db1", "2026-12-01T11:00:00Z"),
            e(Kind::Opened, "disk", "db1", "2026-12-10T10:00:00Z"),
            e(Kind::Opened, "disk", "db2", "2026-12-20T10:00:00Z"),
            e(Kind::Opened, "cpu", "db1", "2026-12-20T10:00:00Z"),
            e(Kind::Opened, "old", "db1", "2026-10-01T10:00:00Z"),
        ];
        let since = "2026-11-23T00:00:00Z".parse().unwrap();
        let r = recurring(&[("moni".into(), l.clone())], since, 2);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].key.as_str(), r[0].openings, r[0].reopenings, r[0].assets.len()), ("disk", 3, 1, 2));
        assert_eq!(recurring(&[("moni".into(), l.clone())], since, 1).len(), 2);
        let t = trend(&[("moni".into(), l)], since);
        assert_eq!(t["moni/disk"]["2026-12-20"], 1);
        assert!(!t.contains_key("moni/old"));
    }
}
