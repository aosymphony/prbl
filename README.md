# ao-prbl — the problem substrate

**Every problem in one place: what makes a condition a problem, the occurrences it opens, the problems behind them, the known errors, and the ledger of every change.**

- Built from the observability side (user 2026-11-11: "observability side is better than the itil side"); the ITIL practice is one of its users.
- Raised by moni and by every family's own failures; explained by lens; worked by the ITIL practice (ifsv, icsv).
- The design: [ao-ao/docs/md/problem-substrate.md](../ao/docs/md/problem-substrate.md).

## What is here

| Crate | What it holds |
|---|---|
| `prbl-lib-core` | the vocabulary: `Problem`, `Severity`, `HealthState` and the `Transition` that opens or closes a problem, `AssetRow` (the dependencies topology suppression reads), `MaintenanceWindow`; the problem's own fold — `apply_transition` (open and resolve from a transition), `acknowledge` |
| `prbl-lib-store` | where problems are kept: a watch's open problems and groups (`problems.json`) and the acknowledgements (`acks.jsonl`) under `$AO_DATA/state/prbl/<source>/<scope>`; the first use copies the source's old acknowledgements once |
| `prbl-lib-escalate` | what is done about an open problem (closed, prbl.enterprise): escalation levels by delay, maintenance and topology suppression, grouping through msgh's correlator, the problem as a msgh event; re-exports the core's fold |

- Both came from moni unchanged, with their tests; moni re-exports them (`moni-lib-core`, `moni-lib-engine-escalate`), so its callers did not change.
- `cargo test --workspace` runs the tests.

## Not here yet

- The GUI's health and problems windows still read moni's watch state (`$AO_DATA/moni/watch/state.json`), which keeps its own working copy of the open problems.
- The problem definitions, the known-error database and the ITIL view (ifsv's problem practice, on its work-in-progress branch).
- A command, a GUI window, other families raising occurrences.
