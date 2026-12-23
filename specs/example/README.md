# PRBL examples

What ships under `specs/example`: one runnable workflow per example (`wf/`) and the fixtures they use (`fixtures/`). This page is what the GUI's examples documents window shows for the prbl family.

- Every example runs in its own sandbox: `AO_HOME`, `AO_DATA` and `HOME` are directories of the run; nothing is read from or written to an installation.
- The fixture: `fixtures/alertmanager-webhook.json` (the body of an Alertmanager webhook: `DiskFull` firing, `CpuHigh` firing and resolved again).
- Names are fictitious: `backup`, `nas1`, `db1:9100`.

## Run them

```sh
aoex sdlc run example --family prbl --list-only true        # the examples by name
aoex sdlc run example --family prbl           # every example, as a smoke test
aoex sdlc run example --family prbl --name raise-and-resolve
```


## The occurrences — group `execute`

| Example | Command | What it shows |
|---|---|---|
| `raise-and-resolve` | `raise occurrence`, `list occurrences`, `show occurrence`, `show ledger` | an occurrence of a source of your own from its opening to its end: the dry run, the opening, the listing, the resolution, both changes in the ledger |
| `alerts-from-a-file` | `raise occurrences`, `list occurrences`, `list groups`, `list recurring` | an Alertmanager webhook's alerts raised as occurrences (dry run first) and read back: open, resolved, recurring |

## Policies — group `govern`

| Example | Command | What it shows |
|---|---|---|
| `set-policy-list-occurrences` | `set policy`, `get policy`, `delete policy` | a parameter policy of `list occurrences` set and shown, its deletion previewed |
