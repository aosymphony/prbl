---
kind: reference
title: PRBL — examples of every command
---

# PRBL: examples of every command

8 commands, 26 examples. Find the task in the list, copy the call, change the names.

Names, paths and addresses are examples (`example.com`, `192.0.2.x`, `/srv/demo`). A secret is always a reference (`safe://…`, `file:…`, `env:…`), never a value.

What stands behind an example:

- **tested in** a scenario: the test suite runs a call with these parameters; names and paths are replaced here. *Needs the real system* means the scenario runs only where that system is present.
- **checked against the command's parameters**: every name and value is accepted, but nobody ran this call in a test.

Every parameter of a command: `aoex prbl <command> --help`. The tests: [`tests.md`](tests.md).

## Find a task

**Look** (see, changing nothing)

| You want to | Command |
|---|---|
| The groups each source keeps | [`list groups`](#prbl-list-groups) |
| One group: its rule, key, root and times, and the occurrences in it | [`show group`](#prbl-show-group) |
| The ledger: every change of every occurrence, who and when, the oldest first | [`show ledger`](#prbl-show-ledger) |
| The occurrences of every source | [`list occurrences`](#prbl-list-occurrences) |
| One occurrence | [`show occurrence`](#prbl-show-occurrence) |
| What went wrong more than once | [`list recurring`](#prbl-list-recurring) |

**Decide** (approve, sign, hand over)

| You want to | Command |
|---|---|
| Open or resolve one occurrence in the store | [`raise occurrence`](#prbl-raise-occurrence) |
| A file of states into the store | [`raise occurrences`](#prbl-raise-occurrences) |

## Look

### prbl list groups

**The groups each source keeps**

```sh
aoex prbl list groups
```

Result: Exit 0; 3 the store does not hold. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**Only this source's**

```sh
aoex prbl list groups --source backup
```

Shows: `--source`. Checked against the command's parameters.

### prbl show group

**One group: its rule, key, root and times, and the occurrences in it**

```sh
aoex prbl show group --group operations
```

Result: Exit 0; 3 there is no such group. Checked against the command's parameters.

**JSON instead of lines**

```sh
aoex prbl show group --group same-trigger:disk-full@20261223T100000Z --json true
```

Shows: `--json true`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

### prbl show ledger

**The ledger: every change of every occurrence, who and when, the oldest first**

```sh
aoex prbl show ledger
```

Result: Exit 0; 3 --since is not a moment, or the store does not hold. Checked against the command's parameters.

**Only this source's; Only the entries of this key**

```sh
aoex prbl show ledger --source moni --key disk-full --asset db2
```

Shows: `--source`, `--key`, `--asset`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**JSON instead of the table**

```sh
aoex prbl show ledger --json true
```

Shows: `--json true`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**Only what happened since a day**

```sh
aoex prbl show ledger --since 2026-12-23 --source wfen
```

Shows: `--since`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

### prbl list occurrences

**The occurrences of every source**

```sh
aoex prbl list occurrences
```

Result: Exit 0; 3 the store does not hold. Checked against the command's parameters.

**Only one state; JSON instead of the table**

```sh
aoex prbl list occurrences --source alertmanager --state all --json true
```

Shows: `--source`, `--state all`, `--json true`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**Only one state**

```sh
aoex prbl list occurrences --state resolved --source wfen
```

Shows: `--state resolved`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**Only one severity**

```sh
aoex prbl list occurrences --source backup --severity info
```

Shows: `--severity info`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**Only one severity**

```sh
aoex prbl list occurrences --source moni --severity critical
```

Shows: `--severity critical`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

### prbl show occurrence

**One occurrence**

```sh
aoex prbl show occurrence --source wfen --key wfen:nightly-backup
```

Result: Exit 0; 3 there is no such occurrence. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**JSON instead of lines; The asset it is wrong on**

```sh
aoex prbl show occurrence --source moni --key disk-full --asset db1 --json true
```

Shows: `--asset`, `--json true`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

**Only this scope of the source**

```sh
aoex prbl show occurrence --source moni --key region --scope prod
```

Shows: `--scope`. Checked against the command's parameters.

### prbl list recurring

**What went wrong more than once**

```sh
aoex prbl list recurring
```

Result: Exit 0; 3 the store does not hold. Checked against the command's parameters.

**Over this many days; Only what opened at least so often**

```sh
aoex prbl list recurring --days 90 --min 3
```

Shows: `--days`, `--min`. Checked against the command's parameters.

**JSON instead of the table**

```sh
aoex prbl list recurring --days 36500 --json true
```

Shows: `--json true`. Tested in [`prbl-read`](../../specs/test/cli/wf/prbl-read.yaml).

## Decide

### prbl raise occurrence

**Open or resolve one occurrence in the store**

```sh
aoex prbl raise occurrence --source backup --key region --asset PUMP-0042 --state problem
```

Result: An occurrence that is open already stays as it is, and so does an `ok` with nothing open: said, exit 0. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex prbl raise occurrence --source backup --key nightly-copy --asset nas1 --state ok --dry-run true
```

Shows: `--state ok`, `--dry-run true`. Result: The text `would be resolved`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**JSON instead of lines**

```sh
aoex prbl raise occurrence --source backup --key nightly-copy --asset nas1 --state ok --json true
```

Shows: `--json true`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**Only one severity**

```sh
aoex prbl raise occurrence \
  --source backup \
  --key nightly-copy \
  --asset nas1 \
  --severity critical \
  --state problem
```

Shows: `--severity critical`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

### prbl raise occurrences

**A file of states into the store**

```sh
aoex prbl raise occurrences --source backup --file /srv/demo/states.jsonl
```

Result: The text `1 opened, 1 resolved, 1 unchanged`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**JSON instead of lines**

```sh
aoex prbl raise occurrences --source backup --file /srv/demo/states.jsonl --json true
```

Shows: `--json true`. Result: The text `2 opened, 1 resolved, 0 unchanged`. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

**See what would happen, and change nothing**

```sh
aoex prbl raise occurrences \
  --source alertmanager \
  --scope prod \
  --file /srv/demo/alertmanager-webhook.json \
  --dry-run true
```

Shows: `--scope`, `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`raise-occurrences`](../../specs/test/cli/wf/raise-occurrences.yaml).

## Without an example

- `delete policy`, `get policy`, `set policy`: the same in every family
