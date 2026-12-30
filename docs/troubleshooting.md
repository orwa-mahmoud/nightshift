# Troubleshooting

Read-only checks first. Do not delete markers, rewrite `rules.json`, or kill processes until the
matching **Repair** says so. Doctor
(`/nightshift:doctor`) prints what Nightshift resolved and classifies offers; invoking it changes
nothing. For a failed night you want to report, use the
[Failed shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=failed_shift.yml)
form — not a paste of the transcript.

Each shift keeps its files in its own folder, `.nightshift/shifts/<name>/`. Below, `night-work` stands for
the name of yours: `ns status` lists them, and `ns path <key>` prints where one file is.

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
| `.nightshift/` directory | This folder holds the project's shifts and records. |
| `.nightshift-link` file | The records are in the folder it names, or in the workspace there. |
| neither | Nightshift is not set up in this folder, or your own project list names the place of its records. |

`ns records-folder` prints the storage location in use, what chose it, and what is wrong when it cannot be used.

An absent `.nightshift/` is not a crash. Run setup from the project you want Nightshift to change
(`/nightshift:setup`). ChatGPT scratch paths
under `/workspace/scratch/` are refused on purpose — open the repository in Codex.

**Repair (link only).** If the task is open on a different folder than the workspace that already
has `.nightshift/`, create an explicit pointer. Nightshift never searches nearby folders:

```sh
ns link-workspace \
  --host-root /absolute/task/root \
  --workspace /absolute/nightshift/workspace
```

Native Windows runs the same verb: `ns.ps1 link-workspace --host-root <path> --workspace <path>`.

Both paths are absolute, and the target must already hold records.

## 1. A command says the project is in an earlier layout

**Symptom:** Start, `ns plan-new` or Doctor says the project keeps its files in an older layout and names
`ns migrate-state`, or a command you typed answers that its name is now another one.

**Check.** Doctor says whether the workspace's version is current, supported but older, or invalid, and
`ns migrate-state` previews the move without changing anything. The current version is 4.

**Repair.** [Migrate an existing project](migrate.md#migrate-an-existing-project) has the steps, also for a
[project with several clones](migrate.md#a-project-shared-through-git-with-several-clones), and the
[new names](migrate.md#commands-and-settings-with-new-names) of commands and settings. In a
[terminal](commands.md#terminal-controls):

```sh
ns migrate-state
ns migrate-state --apply
```

When the version is newer than this plugin supports, or is not a number, the runtime refuses it and leaves it
in place. Upgrade Nightshift. Never downgrade or overwrite it.

## 2. Invalid `.nightshift-link`

**Check.** If `.nightshift-link` exists:

```sh
ls -l .nightshift-link
wc -l .nightshift-link
cat .nightshift-link
```

A valid link is a regular file (not a symlink) with **exactly one path**: the storage location itself, or a
workspace that has one. The path is absolute, or relative to the folder the link is in, with `/` between
folders on every system. Anything else fails closed: hooks and skills will not guess.

**Repair.** `ns records-folder` says what is wrong and names the command that puts it right:

| It says | What to do |
|---|---|
| The folder is not there | Connect its drive, or bring it back. `ns records-folder use <folder>` when it is somewhere else by now, `ns records-folder fresh <folder> --apply` to set a new, empty one up in its place. |
| The folder is not there, and records are in another one | Bring the folder back. When a move to it was cut short, run the same `ns records-folder move <folder> --apply` again. `ns records-folder use <other folder>` uses the records in the other one. |
| The link came through Git and leads outside the project | Look at that folder, then `ns records-folder accept`. |
| The link names no folder with records | `ns records-folder use <folder>` names the right one. |

To work with another workspace's records again, remove the broken file and run
`ns link-workspace --host-root <path> --workspace <path>` (native Windows: `ns.ps1 link-workspace`, same
flags), or work from that workspace.

## 3. Wrong workspace or work target

**Check.** The records live in the resolved workspace. Read the mode first:

```sh
# after resolving the workspace (pwd, or the link target)
sed -n '1p' .nightshift/runtime/work-mode 2>/dev/null
sed -n '1p' .nightshift/runtime/work-target 2>/dev/null
```

Native Windows: `Get-Content -TotalCount 1 .nightshift\runtime\work-mode` and
`Get-Content -TotalCount 1 .nightshift\runtime\work-target`.

Missing `work-mode` means repository for legacy repositories; Start refuses a non-Git folder until
Setup records artifact mode. In repository mode the code repository may be that same
folder, or the single git child named in `.nightshift/runtime/work-target`:

```sh
git -C "$(sed -n '1p' .nightshift/runtime/work-target 2>/dev/null || pwd)" rev-parse --show-toplevel
```

Several Git repositories beside `.nightshift/` with no recorded choice are undecidable: commit guards deny
rather than pick one. `ns work-target --mode workspace --repository <path> --repository <path>` records
[the ones your shifts work on](repositories.md#choose-the-repositories).

In artifact mode the work target is the plain folder itself, so a failing `git -C … rev-parse`
here is expected, not a broken site. Review the output files and the shift's `receipts/` folder instead.
Doctor reports how many item receipts exist and names the newest. When the receipts path is not a
usable folder, Doctor warns and offers to replace it, and Start, Hunt, Quality and Schedule refuse
to begin until it is fixed.

```sh
ls .nightshift/shifts/night-work/receipts 2>/dev/null
```

Native Windows: `Get-ChildItem .nightshift\shifts\night-work\receipts -ErrorAction SilentlyContinue`

**Repair.** Re-run setup and choose the folder explicitly. Do not invent a `work-target` by
hand unless it is the absolute git top-level of the repo you mean. Do not `git init` an artifact
folder to satisfy this page.

## 4. Unreadable rules

**Check.**

```sh
ls -l .nightshift/rules.json
ns doctor   # prints what the shipped reader made of the file
```

Doctor is the authority here because it uses the same reader the hooks use: it prints
`rules.json is a JSON object` and one line per resolved knob, or names the exact reason the file
was rejected. Nightshift never asks you to install a JSON parser for this.

Native Windows runs the same reader: `& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" doctor`.

Watchman refuses to arm when `watchMinutes` is missing or not a whole number, or when
`watchRetrySeconds`, `revivalPrompt`, or `freshRevivalPrompt` are empty. The clock-out stall
guard stands down if `stallMax` / `stallWarnEvery` cannot be read. Editors can validate the file
against the [rules schema](knobs.md#editor-schema) without changing behaviour.

`toolDeny` must contain four native question keys: `AskUserQuestion` for Claude Code,
`request_user_input` for Codex, `AskQuestion` for Cursor, and `ask_question` for Antigravity. Missing one does not activate a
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

**Check.** Use Status and Doctor to identify the affected shift. To locate its markers, use
`ns path stop armed ended session-end pulse lease stall watchman` (native Windows: `ns.ps1 path`
with the same keys). Set `NIGHTSHIFT_SHIFT` to the shift's name in that terminal when several exist, so the paths are
those of the shift you intend to repair. Inspect the marker names and timestamps first.

| Marker | Meaning |
|---|---|
| `STOP` | Stop-work order. The gate releases at the **next stop attempt**; open boxes stay open. Site rules stay armed until then. |
| `.shift-armed` | A shift was started. Without it, the punch list is only a to-do list. |
| `.ended` | The gate already clocked the shift out. |
| `.session-end` | Owner closed the session (Claude, Cursor `aborted`/`user_close`, Codex reason `other`). Watchman stands down; Start re-arms. |
| `.shift-pulse` | Overwrite-only liveness from the bound session. Fresh pulse keeps watchman standing by. |
| `.shift-lease` | Transient process ownership for the bound shift. A watchman advances it before each recovery attempt; do not print or edit its capability line. |
| `.mutex-scope` | Private Windows mutex identity. It persists across shifts so alternate paths and Windows logon sessions share the same lock; do not print, edit, or delete it. |
| `.stall` | Stuck stop-attempt count. Not an ending. |

A leftover `STOP`, `.ended`, `.session-end`, `.shift-pulse`, `.shift-session`, or `.shift-lease` from last night
will surprise tonight. Start clears stale run-control markers before it arms. Do not delete them by
hand while a session is still working the list.

A shift that stopped with items left is paused, not stale: Start resumes it in place. A finished one stays in
`shifts/` until you archive it, contract and gates included, so review them before you add items to its list by
hand. A new plan never inherits them.

**Repair (you want to stop the shift).** From the workspace, run `ns stop-shift` (native Windows:
`ns.ps1 stop-shift`). Add `--shift <name>` when several shifts are present. This records the stop
order and stands down recovery for that shift. A running command finishes, nothing new starts, and the shift is
paused once every agent has left. `--now` ends the agents Nightshift started without waiting, and cuts off what they
run. A conversation you opened is interrupted only by you: press Stop in it.

**Repair (you want a new shift and no session is alive).** Run start. It is what clears last
night's leftovers. Killing `.watchman`'s pid is start's job when that pid is still live.

If Doctor calls the lease malformed, Start fails closed instead. Issue STOP and confirm no session
or watchman is alive, then run Reset (`ns reset-shift`), which clears a lease no live process
holds. Never print, hand-edit, or selectively delete the lease.

## 6. Missing session identity

**Check.** Immediately after arming, Start — and Hunt or Quality when they start immediately —
make a harmless Bash binding probe on POSIX or a
PowerShell binding probe on native Windows. It writes
`.nightshift/shifts/night-work/runtime/.shift-session` before item work. Typical layout: session id, transcript or rollout
path, pid, process start time, host (`claude` or `codex`). Claude fills the process fields when it
can verify them. Codex leaves lines 3–4 empty on POSIX because its hook cannot vouch for a process
identity; native Windows records them when process ancestry is available.

The binding probe also creates `.shift-lease`. It records session scope, host, ownership
generation, a capability field that stays empty until recovery, and the current process witness.
That capability is intentionally not a diagnostic value: use Doctor to see lease validity, host,
generation, mode, and holder liveness without printing it. A missing lease on an older armed
workspace is bootstrapped by the bound session's next tool call.

```sh
sed -n '1,5p' .nightshift/shifts/night-work/runtime/.shift-session 2>/dev/null
```

Native Windows: `Get-Content -TotalCount 5 .nightshift\shifts\night-work\runtime\.shift-session`

A 500 can land **before** the binding probe, so the file may be missing while the punch list is
open. On Claude Code the watchman then treats the newest conversation ending in the host's API-error
event as the wedge and resumes with `--continue`. On Codex, with no recorded id, revival falls
back to a fresh headless session; the punch list on disk is the handover.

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
tail -n 40 .nightshift/shifts/night-work/runtime/shift-log.md
tail -n 20 .nightshift/shifts/night-work/runtime/watchman.log
ls -l .nightshift/shifts/night-work/runtime/.watchman .nightshift/shifts/night-work/runtime/.watchman-tick 2>/dev/null
```

Native Windows: `Get-Content -Tail 40 .nightshift\shifts\night-work\runtime\shift-log.md`

Start launches the watchman with `ns start-watchman`, which waits for the pid file and the
`watchman armed` line and refuses to let work begin without them. A watchman that never armed
leaves its reason in `runtime/watchman.log`. Doctor and Status flag an armed shift that nothing is
watching, with the command that starts its watchman.

Stand-down is success when the night already reached a declared ending. Matching log lines:

| Log (substring) | Host | What it means |
|---|---|---|
| `stop-work order — standing down` | both | `STOP` exists. |
| `shift is owned by` | both | This watchman is the wrong host. The other host's watchman owns the shift. |
| `clean session end` | Claude Code | Owner closed the session on purpose. |
| `owner pressed Esc — standing by` | Claude Code | Interrupt in the transcript tail. Not a death. `STOP` ends the shift. |
| `long silent work; standing by` | Claude Code | Process alive and quiet, still inside `idleWindowMinutes`. A session quiet past that window is stopped and revived. |
| `a claude session is live in this project` | Claude Code | Another Claude process in the project; revival refused to avoid two writers. |
| Codex process or rollout still growing | Codex | Alive; stood by. A live-but-errored Codex session is **not** revived. |
| `watchMinutes missing` / `cannot arm` | both | Unreadable rules. See §4. |
| `outage started` | all | The session stopped and no try brought it back, for the cause the line names. The watchman keeps trying, waiting twice as long each time the cause is the same, up to an hour. A stop-work order, the deadline and a session that works again are still seen in time. |
| `outage over` | all | The outage's start, end, number of tries and cause, and how it ended. The tries themselves are in `runtime/watchman.log`. |
| `is signed out, so the shift waits` | all | The agent's CLI is signed out. The watchman says it once and only asks the CLI until it is signed in, then goes on. |
| `the armed marker is gone` | both | `.shift-armed` is no longer there. Nothing is armed, so nothing is watched. Start re-arms. |
| `the watchman pidfile is gone` / `another watchman owns this site` | Claude Code | `.nightshift/shifts/night-work/runtime/.watchman` was removed or claimed by another loop. |
| `resumed session returned` / `revival returned` | both | Revival succeeded. |

**Repair.** None, if the line is a declared ending. If rules cannot arm, fix `rules.json` and
re-run start. After a watchman stood down over a blocked session, your next message that makes the shift work
brings it back. If the wrong-host watchman stood down, leave it — the recorded host's watchman is
the one that should be running. If you pressed Esc and wanted the night to continue, resume that
session yourself; the watchman will not.

**Codex: the watchman and the sandbox.** Codex cannot be started again from inside its own sandbox, so a
watchman that Start launches there brings nothing back. The next Nightshift hook, which Codex runs outside
the sandbox, starts one outside in its place: the shift log says `moves outside it`, and so does the
conversation. When neither does, Codex does not run the hooks (see §12). Start the watchman in the project
from a terminal of your own with `ns start-watchman --host codex`, or type `$nightshift:start` after a crash.

A command that Codex runs inside its sandbox cannot see the processes outside it. Status and Doctor then say
that the watchman `cannot be checked from inside the Codex sandbox`, and when it last woke: that is not a
stopped watchman. Run `ns status` in a terminal of your own for a certain answer. Stop works from inside:
the watchman obeys the stop-work order within 15 seconds, and Start can go on after that.

**Claude Code signs out.** Its sign-in ends on a fixed date, and using it does not move that date. The Agents
page shows the date and asks for a new sign-in in its last days. For a computer that works unattended for
longer, `claude setup-token` prints a token that lasts a year. Add a connection to Claude Code on the Agents
page, with `CLAUDE_CODE_OAUTH_TOKEN` as the variable its key travels in, and save the token as its key: the
app keeps it in the system keychain.

To report a revival that should have fired and did not, file a
[Failed shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=failed_shift.yml)
with sanitized markers only.

## 8. The watchman revived, but the IDE still shows the error

**Check.** An already-open Claude Code or Codex conversation panel may not reload turns appended by
a headless resume. The unchanged error screen therefore does not prove recovery failed, and the
owner does not need to watch the recovery. The headless session continues against the punch list; if
you want confirmation, see the shift's page in the app, or `runtime/watchman.log` for the watchman's
tries. If the stale process later reports that the shift continued
in a recovered process, the process lease is working: its tool call was rejected before execution.

**Repair.** Close and reopen the recorded conversation from the IDE's conversation history. When a
Claude session ID was recorded, Nightshift writes its `claude --resume <session-id>` command and
IDE deep links to `shift-log.md` after the headless subprocess exits successfully. That may not
happen until the revived session finishes. Until then `runtime/watchman.log` shows the try under way.
A record that Git shares says `ns conversation <label>` instead, which prints the command and the links
on the computer that ran the shift.
Codex records its recovery in the shift log; reopen the durable thread from
history only when you want to inspect or interact with it.

To take over from the stale panel, write in it: the shift is handed to that conversation and the
background session ends. Its answer starts by saying so. Other conversations in the same
project remain ordinary and can work normally; only a second Start is refused while this shift is active.

If Doctor says the lease is malformed, or work was already interleaved before the fence took
effect, run Stop (`/nightshift:stop`) from a separate conversation, or use `ns stop-shift` from a
terminal. Add `--project <path>` when you are outside the project and `--shift <name>` when several
shifts are present. Wait for the active process to stop, inspect the work target and shift log, then
run Start. Leave the lease file to the runtime.

Automatic refresh is tracked in
[anthropics/claude-code#82655](https://github.com/anthropics/claude-code/issues/82655),
[openai/codex#28259](https://github.com/openai/codex/issues/28259), and
[openai/codex#21743](https://github.com/openai/codex/issues/21743). Resolving those display-sync
gaps would remove the manual reopen and make the handoff more consistent; it would not switch
recovery on. The watchman already runs the recovery, and the process lease already fences the stale
session.

## 9. The core is not installed

**Symptom:** a hook, or an `ns` command, prints `the Nightshift core this plugin runs is not
installed`, or `install-core:` followed by a reason.

**Check:** `"<plugin folder>/runtime/ns" install-core --check` (native Windows:
`ns.ps1 install-core --check`) names the version, the platform and where the core belongs.

A notice in a shift that the core `could not be installed, so the watchman tries again` is the same
state, after the agent updated its plugin while the shift ran. The watchman goes on trying, and says why it failed.

**Repair:** run the `npx nightshift-agents@<version>` command the message names. With no Node.js or
no network, download the asset with a browser and run `ns install-core --from <file>`, as
[The core](install.md#the-core) says. Each refusal names its own repair:

- `does not match the SHA-256 pinned`: the file is not the release's. Download it again; nothing
  was installed or run.
- `refused to run the core`: the per-user folder does not allow programs (a `noexec` mount or an
  application-control policy). Point `XDG_DATA_HOME` (`LOCALAPPDATA` on Windows) at a folder that
  does, and run the same command again.
- `publishes no core for`: no core is built for this operating system and processor. Build one in a
  checkout with `cargo build --release --manifest-path core/Cargo.toml`.

## 10. A shift was not filed, or only in part

| You see | Meaning | Do |
| --- | --- | --- |
| `nothing filed: <name> is paused` | The shift has items left, so it waits for Start | Resume it, or add `--carry-forward` to file it for good |
| Doctor reports that an archive was started and did not finish, or Archive exits with status 4 | A filing was cut short. Nothing is lost: every record is in the archive, still live, or both | `ns repair archive --shift <name>`; `--check` first shows what is left |
| `ns repair archive` exits with status 3 | A planning record may be of one of several shifts | Ask the agent to settle it, or run the listed command for the shift it is of. See [what the migration leaves](migrate.md#what-the-migration-leaves) |

[Finish a filing that was cut short](archive.md#finish-a-filing-that-was-cut-short) has the details.

## 11. A record cannot be read

A receipt, a decision or a plan that is not readable text, or is gone, is one damaged file: the
other records, shifts and projects still open. Run `ns repair record --file <path>`.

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

When a fix on the Health page, or an archive from the app, does not work, **Report this problem**
opens the repository's bug form with the agent's program and version, the plugin version, the
system, what happened, the steps and the error already filled. Names of projects, shifts and
people, folder paths, addresses and keys are taken out first, and the text says what was taken
out. You read the form on GitHub, change what you want and submit it; nothing is sent by itself.
An agent that looked for the cause can write the same report. The form opens only after you
choose **Open the form on GitHub**.

## 13. A Builder's worktree stays, or work is not merged

`ns status` names each Builder's worktree that stays and each item whose work is not in the shift yet, with
the reason and the command that moves it on. [Worktrees leave by themselves](agents.md#worktrees-leave-by-themselves) lists the reasons. Put right
what it names, then run `ns release-worktrees`, or `ns integrate --item <id>` for the work. Never delete a
worktree to go on: it may hold the only copy of a change.

## 14. `ns extend`, `ns set-rule` or `ns profile-review` is refused

The command makes a change only when your whole message asks for exactly that change. Answer the one question
the agent puts to you with `yes`, write one of the [messages that count](shift-lifecycle.md#which-messages-count),
accept the change on the shift's page in the app, or type the command in your own terminal. A background shift,
a revived session and an item's agent cannot make it.

## 15. The app opens an older version, or not at all

`ns ui` opens the app that is already running. When that one is of another version, the command says so: close
it, then run the command again. [Open it](app.md#open-it) has the options.

## Known limitations

- **A tick is the agent's claim.** The clock-out gate checks that every box is ticked and that the
  receipts and the diagram your rules ask for are written, not that the work behind a tick is right.
  Receipts and evidence are there for your review.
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
  watchman revives through the CLI reports the model and the tokens of that session:
  [Token usage](receipts.md#token-usage-is-measured-by-the-runtime).
- **Native Windows:** Git Bash as the hook shell is not yet CI-verified, and a split Windows/WSL
  shift or a workspace on a network share is unsupported:
  [Choose the runtime deliberately](windows.md#choose-the-runtime-deliberately).

## See also

- [Command reference](commands.md#command-reference) — setup, start, status, doctor, stop, reset, purge, schedule
- [Shift modes](shift-modes.md#shift-modes) — copyable Hunt and Quality launch combinations
- [Owner knobs](knobs.md#owner-knobs) — `rules.json` and env overrides
- [First-night safety checklist](first-night-checklist.md#first-night-safety-checklist)
- [Security policy](../SECURITY.md#security-policy) — security issues are reported in public issues

---

[Open the command reference](commands.md#command-reference) · [Documentation index](README.md#documentation)
