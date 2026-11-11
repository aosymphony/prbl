# ao-probl — the problem substrate

**Every problem in one place: what makes a condition a problem, the occurrences it opens, the problems behind them, the known errors, and the ledger of every change.**

- Built from the observability side (user 2026-11-11: "observability side is better than the itil side"); the ITIL practice is one of its users.
- Raised by moni and by every family's own failures; explained by lens; worked by the ITIL practice (isvf, isvm).
- The design: [ao-ao/docs/md/problem-substrate.md](../ao-ao/docs/md/problem-substrate.md).

## State

- Nothing is built here yet.
- The first step moves moni's problem code in unchanged, behind the same tests: the problem type, acknowledgement, escalation, maintenance and topology suppression, grouping through msgh's correlator (`ao-moni/lib/engine/escalate`, `ao-moni/lib/core`).
