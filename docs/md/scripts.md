---
kind: reference
topic: scripts
---

# PRBL scripts

*The shell entry point of the problem substrate and the shell forms of its cards. The commands themselves are in [`commands.md`](commands.md).*

## The entry point

- `scripts/aoex.sh` delegates every command to the fleet driver: [the entry point](../../../ao/docs/md/scripts.md#the-entry-point).

```sh
aoex sdlc run test --family prbl          # the shell scenario suite
aoex sdlc run example --family prbl --name raise-and-resolve
```

## The shell forms of the cards

- `scripts/wf/atomic/<command>.sh` — one standalone shell form per card of `specs/run/wf/atomic/`: the compiled command as plain shell, for a host without the workflow engine.
- How the shell forms are made and run: [the shell forms of the cards](../../../ao/docs/md/scripts.md#the-shell-forms-of-the-cards-in-every-family).
