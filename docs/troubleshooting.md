# Troubleshooting

Read-only checks first. Do not delete markers, rewrite `rules.json`, or kill processes until the
matching **Repair** says so. Doctor
(`/nightshift:doctor`) prints what Nightshift resolved and classifies offers; invoking it changes
nothing. For a failed night you want to report, use the
[Failed shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=failed_shift.yml)
form — not a paste of the transcript.

Use the dispatcher in your installed plugin from the folder that holds `.nightshift/`:

| To | Run | Native Windows |
| --- | --- | --- |
| Stop a shift and stand down recovery | `ns stop-shift [--shift <name>]` | `ns.ps1 stop-shift [--shift <name>]` |
| Delete this project's `.nightshift/` | `ns purge-workspace --confirm-path <path to .nightshift>` | `ns.ps1 purge-workspace --confirm-path <path to .nightshift>` |

See [Terminal controls](commands.md#terminal-controls) for dispatcher paths and the manual stop-work
marker for each layout. How recovery differs per host is in
[How Nightshift works](how-it-works.md#recovery), and the Windows boundary in
[Native Windows](windows.md#native-windows).

## 0. Where is the site?

**Check.** From the folder you opened in Claude Code or Codex:

```sh
pwd
ls -ld .nightshift .nightshift-link 2>/dev/null
```

Native Windows PowerShell: `Get-Location` and
`Get-Item -Force .nightshift,.nightshift-link -ErrorAction SilentlyContinue`.

| You see | Meaning |
|---|---|
| `.nightshift/` directory | This folder owns run state. |
| `.nightshift-link` file, no directory | This task root points at another workspace. |
| neither | Nightshift is not set up here. |

An absent `.nightshift/` is not a crash. Run setup from the project you want Nightshift to change
(`/nightshift:setup`). ChatGPT scratch paths
under `/workspace/scratch/` are refused on purpose — open the repository in Codex.

**Repair (link only).** If the task is open on a different folder than the workspace that already
has `.nightshift/`, create an explicit pointer. Nightshift never searches nearby folders:

```sh
"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" link-workspace \
  --host-root /absolute/task/root \
  --workspace /absolute/nightshift/workspace
```

Native Windows runs the same verb: `ns.ps1 link-workspace --host-root <path> --workspace <path>`.

The target must already contain `.nightshift/`. Relative, missing, multiline, and symlink pointers
are rejected.

## 1. Unsupported or malformed `state-version`

**Check.** After resolving the workspace:

```sh
ls -l .nightshift/state-version
cat .nightshift/state-version
```

Doctor reports whether this workspace's marker is current, supported but older, or invalid.
Layout 3 keeps each shift under `.nightshift/runs/<run>/`. Layout 2 groups one shift's files by
purpose. Layout 1 and a missing marker (legacy layout 0) keep state at the top of `.nightshift/`.
The runtime refuses unsupported or malformed markers and leaves them in place.

**Repair.** Upgrade Nightshift when the marker is newer than this plugin supports. Never
downgrade or overwrite a future version. To move an older workspace into the current layout,
preview the move while unarmed:

```sh
"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" migrate-state
```

On native Windows:

```powershell
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" migrate-state --project C:\path\to\workspace
```

The preview lists every move with its old and new path, every link it rewrites, every conflict
and every file it leaves in place, and changes nothing. Run it again with `--apply` to make exactly
those changes. It refuses while a shift is armed, a watchman is alive or a lock is held, refuses by
name a file present at both paths with different content, never deletes or overwrites anything,
and writes `state-version` last, so running it again finishes an interrupted move. Doctor offers it
as a confirmation repair; invoking Doctor does not run it.

**A project shared through Git.** Migrate in one clone and commit. Every other clone pulls, then runs
the same command. Between the two, the pulled records are in their new folders and the clone's own
private files (runtime files, evidence, messages) are still under `runs/`, `run/` and the old archive
folders, where the ignore file keeps them out of Git. Doctor offers the move, and Start waits for it.
The apply puts each private file into the pulled folder of its shift. A file whose place another file
holds stays and is named; keep one of the two, then run it again. Clones that each migrated before
pulling hold the same records, so they merge as usual. Keep the old lines in
`.nightshift/.gitignore` until every clone has migrated.

## 2. Invalid `.nightshift-link`

**Check.** If `.nightshift-link` exists:

```sh
ls -l .nightshift-link
wc -l .nightshift-link
cat .nightshift-link
```

A valid link is a regular file (not a symlink) with **exactly one absolute path** to a directory
that contains `.nightshift/`. Anything else fails closed: hooks and skills will not guess.

**Repair.** Remove the broken file and run `ns link-workspace --host-root <path> --workspace <path>`
again (native Windows: `ns.ps1 link-workspace`, same flags), or work from the workspace
that already owns `.nightshift/`. Do not hand-write a relative path.

## 3. Wrong workspace or work target

**Check.** Run state lives in the resolved workspace. Read the mode first:

```sh
# after resolving the workspace (pwd, or the link target)
sed -n '1p' .nightshift/run/work-mode 2>/dev/null
sed -n '1p' .nightshift/run/work-target 2>/dev/null
```

Native Windows: `Get-Content -TotalCount 1 .nightshift\run\work-mode` and
`Get-Content -TotalCount 1 .nightshift\run\work-target`.

Missing `work-mode` means repository for legacy repositories; Start refuses a non-Git folder until
Setup records artifact mode. In repository mode the code repository may be that same
folder, or the single git child named in `.nightshift/run/work-target`:

```sh
git -C "$(sed -n '1p' .nightshift/run/work-target 2>/dev/null || pwd)" rev-parse --show-toplevel
```

Two git repositories as siblings of `.nightshift/` with no `work-target` is undecidable: commit
guards deny rather than pick one.

In artifact mode the work target is the plain folder itself, so a failing `git -C … rev-parse`
here is expected, not a broken site. Review the output files and `.nightshift/receipts/` instead.
Doctor reports how many item receipts exist and names the newest. When the receipts path is not a
usable folder, Doctor warns and offers to replace it, and Start, Hunt, Quality and Schedule refuse
to begin until it is fixed.

```sh
ls .nightshift/receipts 2>/dev/null
```

Native Windows: `Get-ChildItem .nightshift\receipts -ErrorAction SilentlyContinue`

**Repair.** Re-run setup and choose the folder explicitly. Do not invent a `work-target` by
hand unless it is the absolute git top-level of the repo you mean. Do not `git init` an artifact
folder to satisfy this page.

## 4. Unreadable rules

**Check.**

```sh
ls -l .nightshift/rules.json
"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" doctor   # prints what the shipped reader made of the file
```

Doctor is the authority here because it uses the same reader the hooks use: it prints
`rules.json is a JSON object` and one line per resolved knob, or names the exact reason the file
was rejected. Nightshift never asks you to install a JSON parser for this.

Native Windows runs the same reader: `& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" doctor`.

Watchman refuses to arm when `watchMinutes` is missing or not a whole number, or when
`watchRetrySeconds`, `revivalPrompt`, or `freshRevivalPrompt` are empty. The clock-out stall
guard stands down if `stallMax` / `stallWarnEvery` cannot be read. Editors can validate the file
against the [rules schema](knobs.md#editor-schema) without changing behaviour.

`toolDeny` must contain three native question keys: `AskUserQuestion` for Claude Code,
`request_user_input` for Codex, and `AskQuestion` for Cursor. Missing one does not activate a
hidden default; that question call is denied with a configuration repair. A non-empty value denies
with that message and an empty value explicitly allows the tool.

Tool-name matching needs no `jq` and no `python3`: the core parses `rules.json` and the hook
payload itself, and an unreadable or unsupported file fails closed rather than arming with a
guess. An MCP payload that cannot be decoded is treated as if it addressed the process lease and
denied.

**Repair.** Re-run setup and accept missing keys it offers. Do not paste a half-file over an
owner-edited `rules.json`. During an active shift the session working the night is denied
editing this file — change it yourself between sessions.

## 5. STOP vs stale arming

**Check.** Use Status and Doctor to identify the affected run. To locate its markers, use
`ns path stop armed ended session-end pulse lease stall watchman` (native Windows: `ns.ps1 path`
with the same keys). Set `NIGHTSHIFT_SHIFT` to the run name in that terminal when several runs exist.
Inspect the marker names and timestamps first. The run-aware paths keep the inspection scoped to
the run you intend to repair.

| Marker | Meaning |
|---|---|
| `STOP` | Stop-work order. The gate releases at the **next stop attempt**; open boxes stay open. Site rules stay armed until then. |
| `.shift-armed` | A shift was started. Without it, `punch-list.md` is only a to-do file. |
| `.ended` | The gate already clocked the shift out. |
| `.session-end` | Owner closed the session (Claude, Cursor `aborted`/`user_close`, Codex reason `other`). Watchman stands down; Start re-arms. |
| `.shift-pulse` | Overwrite-only liveness from the bound session. Fresh pulse keeps watchman standing by. |
| `.shift-lease` | Transient process ownership for the bound shift. A watchman advances it before each recovery attempt; do not print or edit its capability line. |
| `.mutex-scope` | Private Windows mutex identity. It persists across shifts so alternate paths and Windows logon sessions share the same lock; do not print, edit, or delete it. |
| `.stall` | Stuck stop-attempt count. Not an ending. |

A leftover `STOP`, `.ended`, `.session-end`, `.shift-pulse`, `.shift-session`, or `.shift-lease` from last night
will surprise tonight. Start clears stale run-control markers before it arms. Do not delete them by
hand while a session is still working the list.

A leftover Shift contract is what is still live before Archive. While an item is open or stopped,
Archive and Start leave the contract in place. When the shift has ended and nothing is open or
stopped, Archive files that contract with the items and removes the live list; a run folder moves
with it. Until that filing, `punch-list.md` can have zero open boxes and still name last night's
branch, release, and issue-close list, and the next Hunt cut inherits that text. Status and Doctor
report a contract that is still live; review it before composing a new campaign. Do not delete the
punch list by hand to clear it. Re-run Setup while Items are empty to be offered a restore of the
shipped contract.

**Repair (you want to stop the shift).** From the workspace, run `ns stop-shift` (native Windows:
`ns.ps1 stop-shift`). Add `--shift <name>` when several runs are present. This records the stop
order and stands down recovery for that run. The active session honors the order at its next
stop attempt.

**Repair (you want a new shift and no session is alive).** Run start. It is what clears last
night's leftovers. Killing `.watchman`'s pid is start's job when that pid is still live.

If Doctor calls the lease malformed, Start fails closed instead. Issue STOP and confirm no worker
or watchman is alive, then run Reset (`ns reset-shift`), which clears a lease no live process
holds. Never print, hand-edit, or selectively delete the lease.

## 6. Missing session identity

**Check.** Immediately after arming, Start — and Hunt or Quality when they start immediately —
make a harmless Bash binding probe on POSIX or a
PowerShell binding probe on native Windows. It writes
`.nightshift/run/.shift-session` before item work. Typical layout: session id, transcript or rollout
path, pid, process start time, host (`claude` or `codex`). Claude fills the process fields when it
can verify them. Codex leaves lines 3–4 empty on POSIX because its hook cannot vouch for a process
identity; native Windows records them when process ancestry is available.

The binding probe also creates `.shift-lease`. It records session scope, host, ownership
generation, a capability field that stays empty until recovery, and the current process witness.
That capability is intentionally not a diagnostic value: use Doctor to see lease validity, host,
generation, mode, and holder liveness without printing it. A missing lease on an older armed
workspace is bootstrapped by the bound session's next tool call.

```sh
sed -n '1,5p' .nightshift/run/.shift-session 2>/dev/null
```

Native Windows: `Get-Content -TotalCount 5 .nightshift\run\.shift-session`

A 500 can land **before** the binding probe, so the file may be missing while the punch list is
open. On Claude Code the watchman then treats the newest conversation ending in the host's API-error
event as the wedge and resumes with `--continue`. On Codex, with no recorded id, revival falls
back to a fresh headless run; the punch list on disk is the handover.

An armed site with no session record holds no conversation to the shift: the clock-out gate
releases every stop and the shift rules bind no one until Start binds a conversation again. The one
exception is the conversation a surviving lease still names, as after a stop-work order: it stays
on shift.

**Repair.** Do not invent a session id. If the shift is still armed and boxes are open, let the
watchman run, or run Start in a fresh session so it binds that conversation. Pasting an id from
another project will append to the wrong conversation.

## 7. Watchman stood down or will not revive

**Check (read-only).** Tail the journal; do not truncate it:

```sh
tail -n 40 .nightshift/run/shift-log.md
tail -n 20 .nightshift/run/watchman.log
ls -l .nightshift/run/.watchman .nightshift/run/.watchman-tick 2>/dev/null
```

Native Windows: `Get-Content -Tail 40 .nightshift\run\shift-log.md`

Start launches the watchman with `ns start-watchman`, which waits for the pid file and the
`watchman armed` line and refuses to let work begin without them. A watchman that never armed
leaves its reason in `run/watchman.log`, and Doctor and Status flag an armed shift that nothing is
watching.

Stand-down is success when the night already reached a declared ending. Matching log lines:

| Log (substring) | Host | What it means |
|---|---|---|
| `stop-work order — standing down` | both | `STOP` exists. |
| `shift is owned by` | both | This watchman is the wrong host. The other host's watchman owns the shift. |
| `clean session end` | Claude Code | Owner closed the session on purpose. |
| `owner pressed Esc — standing by` | Claude Code | Interrupt in the transcript tail. Not a death. `STOP` ends the shift. |
| `long silent work; standing by` | Claude Code | Process alive and quiet, still inside `idleWindowMinutes`. A worker quiet past that window is stopped and revived. |
| `a claude session is live in this project` | Claude Code | Another Claude process in the project; revival refused to avoid two writers. |
| Codex process or rollout still growing | Codex | Alive; stood by. A live-but-errored Codex session is **not** revived. |
| `watchMinutes missing` / `cannot arm` | both | Unreadable rules. See §4. |
| `all N attempts failed` | Claude Code | Revival failed; the next knock comes at the interval. |
| `backing off, knocking again in Mm` | Claude Code | The last error named a limit. The wait doubles, up to an hour; a pulse or a revival puts it back to the interval. |
| `the armed marker is gone` | both | `.shift-armed` is no longer there. Nothing is armed, so nothing is watched. Start re-arms. |
| `the watchman pidfile is gone` / `another watchman owns this site` | Claude Code | `.nightshift/run/.watchman` was removed or claimed by another loop. |
| `resumed session returned` / `revival returned` | both | Revival succeeded. |

**Repair.** None, if the line is a declared ending. If rules cannot arm, fix `rules.json` and
re-run start. If the wrong-host watchman stood down, leave it — the recorded host's watchman is
the one that should be running. If you pressed Esc and wanted the night to continue, resume that
session yourself; the watchman will not.

To report a revival that should have fired and did not, file a
[Failed shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=failed_shift.yml)
with sanitized markers only.

## 8. The watchman revived, but the IDE still shows the error

**Check.** An already-open Claude Code or Codex conversation panel may not reload turns appended by
a headless resume. The unchanged error screen therefore does not prove recovery failed, and the
owner does not need to watch the recovery. The headless worker continues against the punch list; if
you want confirmation, inspect `shift-log.md` for the watchman's revival attempt rather than
sending another prompt from that panel. If the stale process later reports that the shift continued
in a recovered process, the process lease is working: its tool call was rejected before execution.

**Repair.** Close and reopen the recorded conversation from the IDE's conversation history. When a
Claude session ID was recorded, Nightshift writes its `claude --resume <session-id>` command and
IDE deep links to `parking-lot.md` after the headless subprocess exits successfully. That may not
happen until the revived run finishes. `shift-log.md` provides an optional live receipt through its
`resume attempt` entry. Codex records its recovery in the shift log; reopen the durable thread from
history only when you want to inspect or interact with it.

Do not continue in the stale panel while the headless process may still be active. The lease fences
observable shift tools there, but it cannot refresh the display. Other conversations in the same
project remain ordinary and can work normally; only a second Start is refused while this shift is
active.

If Doctor says the lease is malformed, or work was already interleaved before the fence took
effect, run Stop (`/nightshift:stop`) from a separate conversation, or use `ns stop-shift` from a
terminal. Add `--project <path>` when you are outside the project and `--shift <name>` when several
runs are present. Wait for the active process to stop, inspect the work target and shift log, then
run Start. Leave the lease file to the runtime.

Automatic refresh is tracked in
[anthropics/claude-code#82655](https://github.com/anthropics/claude-code/issues/82655),
[openai/codex#28259](https://github.com/openai/codex/issues/28259), and
[openai/codex#21743](https://github.com/openai/codex/issues/21743). Resolving those display-sync
gaps would remove the manual reopen and make the handoff more consistent; it would not switch
recovery on. The watchman already runs the recovery, and the process lease already fences the stale
worker.

## 9. The core is not installed

**Symptom:** a hook, or an `ns` command, prints `the Nightshift core this plugin runs is not
installed`, or `install-core:` followed by a reason.

**Check:** `"<plugin folder>/runtime/ns" install-core --check` (native Windows:
`ns.ps1 install-core --check`) names the version, the platform and where the core belongs.

**Repair:** run `ns install-core` without `--check`. Each refusal names its own repair:

- `could not download`: the network or a proxy blocked the release. Download the named asset with a
  browser and run `ns install-core --from <file>`.
- `does not match the SHA-256 pinned`: the file is not the release's. Download it again; nothing
  was installed or run.
- `refused to run the core`: the per-user folder does not allow programs (a `noexec` mount or an
  application-control policy). Point `XDG_DATA_HOME` (`LOCALAPPDATA` on Windows) at a folder that
  does, and run `ns install-core` again.
- `publishes no core for`: no core is built for this operating system and processor. Build one in a
  checkout with `cargo build --release --manifest-path core/Cargo.toml`.

## 10. An archive was cut short

Doctor reports `an archive of <run> to <folder> was started and did not finish`. Nothing is lost: every
record is in the archive folder, still live, or both. Finish it with
`ns repair archive --shift <run>`; `--check` first shows what it would file. See
[Finish an archive that was cut short](archive.md#finish-an-archive-that-was-cut-short).

## 11. A record cannot be read

A receipt, a decision or a plan that is not readable text, or is gone, is one damaged file: the
other records, runs and projects still open. Run `ns repair record --file <path>`.

- The bytes that are there are kept first, beside the file, as `<file>.damaged-<time>`.
- When the last commit that touched the file and the version Git has staged agree, or only one
  exists, that version is put back, and the command says where it came from. Anything written
  after it is only in the kept bytes.
- When they disagree, each is written beside the file as `<file>.candidate-1`, `-2`, nothing is
  put back, and the command exits 3. Choose one, or merge them, and save it as the record.
- With no surviving copy nothing is put back. Nightshift never makes up a decision, a test
  result, a tick or a permission for what is missing.

A page that is a view of the records (a receipts index, the decisions pages, the history table)
is rebuilt with `ns pages`. Afterwards open the record where you read it, in the project or in
the app, and check that it shows what you expect.

## 12. A host's hooks are missing

`ns doctor --json` and the app's Health page mark a host as broken when it has no Nightshift
plugin, has the skills without the runtime, or has a copy whose runtime cannot run.
`ns repair hooks --host <host>` installs or updates it with that host's own commands; start a new
conversation in the host afterwards so the hooks load. A plugin turned off in the host's own
settings is turned back on there: Nightshift changes no host's settings.

## Known limitations

- **A tick is the agent's claim.** The clock-out gate checks that every box is ticked, not that
  the work behind it is right. Receipts and evidence are there for your review.
- **The guards are hardening, not a sandbox.** They see the tool calls the host passes to its hooks.
  A shift can do what the host session allows, minus the rules you set in
  [Owner knobs](knobs.md#owner-knobs).
- **An unattended shift cannot answer permission prompts.** Choose permissions before it starts;
  the [first-night checklist](first-night-checklist.md#first-night-safety-checklist) covers it.
- **Recovery needs evidence from the host.** Each host's watchman revives a session only on positive
  evidence, and what counts differs per host: [Recovery](how-it-works.md#recovery).
- **Cursor reports fewer token figures.** Claude Code and Codex give full figures for every item.
  The Cursor app reports usage once per agent turn, so a turn that covers several items is shared
  rather than split, and a hook payload reports no reasoning tokens. A Cursor session the
  watchman revives through the CLI reports the model and the tokens of that run:
  [Token usage](receipts.md#token-usage-is-measured-by-the-runtime).
- **Native Windows:** Git Bash as the hook shell is not yet CI-verified, and a split Windows/WSL
  run or a workspace on a network share is unsupported:
  [Choose the runtime deliberately](windows.md#choose-the-runtime-deliberately).

## See also

- [Command reference](commands.md#command-reference) — setup, start, status, doctor, stop, reset, purge, schedule
- [Shift modes](shift-modes.md#shift-modes) — copyable Hunt and Quality launch combinations
- [Owner knobs](knobs.md#owner-knobs) — `rules.json` and env overrides
- [First-night safety checklist](first-night-checklist.md#first-night-safety-checklist)
- [Security policy](../SECURITY.md#security-policy) — security issues are reported in public issues

---

[Open the command reference](commands.md#command-reference) · [Documentation index](README.md#documentation)
