---
name: stop
description: Issue a stop-work order and stand down recovery while keeping unfinished items open.
license: MIT
metadata:
  internal: true
---

Record a stop-work order for the selected run so the owner can review and resume it later.

Resolve the installed plugin root to an absolute `$NIGHTSHIFT_PLUGIN_ROOT` — `${CLAUDE_PLUGIN_ROOT}`
on Claude Code, `$PLUGIN_ROOT` on Codex when set, otherwise the absolute path this skill was
attached from (`skills/stop/SKILL.md`). Run every command below through
`"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns"` — native Windows: `& "$NIGHTSHIFT_PLUGIN_ROOT\runtime\windows\ns.ps1"`
in the PowerShell tool, same verbs — which resolves the host and the workspace; `ns help` lists the
verbs, and `ns bind` prints the six resolved facts (`TASK_ROOT`, `NIGHTSHIFT_WORKSPACE`, `NS`,
`NIGHTSHIFT_PLUGIN_ROOT`, `HOST`, `SOURCE`); `$NS` below is that `NS`. Never a bare relative path: the working
directory persists between calls. Each `$NS/...` path below is where the current layout keeps that file;
`ns path <key>` prints where this workspace keeps it, and `ns path --list` names every key.

Run the trusted helper so the runtime selects the run and resolves its control files:

```bash
"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" stop-shift
```

The helper writes the selected run's stop marker with a reason and timestamp, logs the order, and
stands down its verified watchman. It drops the run's session claim. The selected run remains
armed until the active session's next stop attempt, when the gate records clock-out. The deadline,
punch list, rules, and receipts stay on disk. Open boxes stay open.

When the workspace holds several runs, Stop acts on one run: the owner's named run with
`--run <name>` (native Windows: `-Run`), or the run this conversation works on. With several runs and
none named it stops nothing and lists them, and an unknown name is refused the same way: ask which
run the owner means only when the request did not name one, then run Stop for that run. Stopping one
run leaves every other run working. Stopping a shift also stops each of its helpers: the helper gets
its own stop-work order, its worker is ended, and what it left in its worktree stays on disk; the
stop helper prints one `helper <name> <item> <state>` line for each.

Report the helper's `open-items` count and that the deadline was preserved. A second Stop is safe.

Resume later with Start (`/nightshift:start` on Claude Code, or ask Nightshift to start on Codex).
Start clears the pause markers and begins a new ownership lease. A future preserved deadline
remains the deadline. Run Reset before Start if you want to clear an expired deadline.

This works from the bound conversation, from a helper conversation, and when a failed clock-out left a recovery nonce that still fences the recorded conversation.

For manual stop-work markers, the terminal command reference lists the path for each layout.
