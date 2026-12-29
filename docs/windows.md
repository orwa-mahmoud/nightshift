# Native Windows

Native Windows runs the same Nightshift core as macOS and Linux, started by a PowerShell launcher
(`runtime\windows\ns.ps1`). It does not use WSL or depend on Git Bash, Node.js, Python, `jq`, a
proxy, or a second agent runtime.

## Choose the runtime deliberately

- **Native Windows** works when Claude Code or Codex run in PowerShell, Git is installed natively,
  PowerShell 5.1 or later is present, and the workspace is on a local NTFS volume. CI builds the
  core and runs its tests on Windows under PowerShell 5.1 and 7; it does not load an authenticated
  host session.
- **WSL is supported as Linux.** Install and run the host, plugin, repository, and watchman inside
  the same WSL distribution, then use the POSIX commands documented elsewhere.
- **A split Windows/WSL shift is unsupported.** Do not keep the host process on one side and the
  workspace, hooks, or watchman on the other.
- **Network shares and filesystems without Windows access lists are unsupported for an active
  shift.** The session and lease records are given an access list of their own, and a volume that
  cannot hold one fails the write rather than leaving the record readable by others.

Installing Git for Windows is optional for Claude Code itself. Repository mode's work-target,
commit, and local receipts-repository snapshot require native Git. Artifact mode records
completion in the item receipt, with optional source receipts and no work-target commit.

## How it runs

The native path uses the same on-disk contract and marker names as macOS and Linux:

- Claude Code has no Windows-only command field in a plugin hook manifest, so each hook entry is a
  small launcher that POSIX shells and PowerShell both read; on Windows it runs
  `ns.ps1 hook claude <hook>`. Codex uses its documented `commandWindows` override, an encoded
  PowerShell command that runs `ns.ps1 hook codex <hook>`. When Cursor also loads the Claude
  Code copy, the core lets the first copy still answering do the event. The other gives
  the same reply when that reply refuses a tool call or a stop, and prints nothing when
  the reply only adds words.
- PreToolUse binds one session, creates and enforces the process lease, protects `rules.json` and
  lease state, applies exact `toolDeny` keys, and enforces configured command and commit guards.
- Stop honors `STOP` first, releases completed or expired shifts, records stalls, commits optional
  receipts, and blocks while open Items remain.
- The watchman advances the lease before every child, passes the generation and nonce in that
  child's environment, and runs recovery in the persisted work target.
- Owner commands (gates, `shift.prepare`, `notifyCommand`) run in Windows PowerShell.
- Session and lease records are written to a temporary file, given an access list that grants
  only the current user and Local System, then moved into place.

## Setup and start

Use the normal commands, `/nightshift:setup` and `/nightshift:start`. The skills select their
PowerShell commands when the host is native Windows.

To change a project's storage location, use `ns records-folder` ([Keep the records in another
folder](setup.md#keep-the-records-in-another-folder)). When the opened folder is not the Nightshift workspace,
link it after confirming both absolute paths:

```powershell
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" link-workspace `
  --host-root C:\path\to\task --workspace C:\path\to\workspace
```

Use the terminal stop command with an explicit project path when you are outside the workspace:

```powershell
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" stop-shift `
  --project C:\path\to\task
```

Reset drops the deadline afterward (`ns.ps1 reset-shift`). Purge deletes only that project's
`.nightshift\` after `--confirm-path` matches the canonical directory
(`ns.ps1 purge-workspace`), and refuses a drive's root and Windows' own folders. None of them
uninstall the plugin.

Add `--shift <name>` to select a named shift. The command records the order and stands down recovery
for that shift. The active session honors the order at its next stop attempt. For the manual marker,
see [Terminal controls](commands.md#terminal-controls).

## Task Scheduler

Generate and inspect a task without registering it:

```powershell
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" schedule `
  --project C:\path\to\workspace --preflight
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" schedule `
  --project C:\path\to\workspace --at 04:05
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" schedule `
  --project C:\path\to\workspace --list
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" schedule `
  --project C:\path\to\workspace --remove
```

The generator prints one PowerShell registration command and the complete XML. The action invokes
`powershell.exe` with an encoded command, preserves paths containing spaces and quotes, writes
output to `.nightshift\runtime\scheduled.log`, and registers nothing itself. The `Nightshift-*` task
name is derived from the workspace path and lives in Task Scheduler's root folder, so first
registration needs no separate folder. `MultipleInstancesPolicy` is `IgnoreNew`, so Task Scheduler
and the process lease both refuse overlapping starts.

The generated task uses the current user's interactive token. It can make a missed start when that
user is next logged in, but it does not wake or power on the machine and does not survive a logout
as a credentialed background account. Configure a credentialed task yourself only if that broader
Windows trust boundary is intentional.

## Doctor and the other commands

The same launcher runs Doctor, state migration, archive retention, the support bundle, receipt
filing and the output normaliser:

```powershell
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" doctor --project C:\path\to\workspace
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" migrate-state --project C:\path\to\workspace
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" retain-history --project C:\path\to\workspace
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" export-support --project C:\path\to\workspace
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" archive-receipts --project C:\path\to\workspace
& "$env:CLAUDE_PLUGIN_ROOT\runtime\windows\ns.ps1" normalize-output --format eslint-json --input C:\path\to\eslint.json
```

In a plain folder without Git (artifact mode), Doctor reports how many item receipts exist and names
the newest. When the receipts path is not a usable folder, Doctor warns and offers to replace it,
and Start, Hunt, Quality and Schedule refuse to begin until it is fixed. Entries that need a
repository are skipped there; [Shift modes](shift-modes.md#tools-and-workspaces) lists them.

## Process evidence and recovery

The core reads the system's own process list, and command lines through CIM (`Win32_Process`); a
recorded holder is identified by both its PID and its creation time. A process query that is denied
or unavailable is treated as uncertainty and the watchman stands down. It never converts missing
evidence into permission to spawn. Stopping a session ends its whole process tree with `taskkill`.

Windows does not report another process's working folder, so a watchman that looks for a host
process working in the project cannot tell one project from another there. That can delay
recovery when an unrelated session is open elsewhere, but it cannot create a second writer.

The host UI has the same display boundary on Windows as on other systems: a headless resume can
continue the durable conversation without refreshing an already-open panel. Reopen the recorded
thread to inspect or interact with it; the process lease already fences stale observed tool calls.

## Rule details

The core parses `rules.json` itself. `forbiddenCommands` and `neverCommitPatterns` are extended
regular expressions, POSIX classes such as `[[:space:]]` included. An invalid command or commit
pattern fails closed and names `NIGHTSHIFT_FORBIDDEN_COMMANDS` or
`NIGHTSHIFT_NEVER_COMMIT_PATTERNS`; fix it in session settings. `neverCommitPatterns` is
case-insensitive. Implicitly staging commits (`-a`, `--all`, or a pathspec after `--`) inspect
`git diff HEAD`, the same content those commits would write. `expectedEmail` compares
`git config user.email` in the target repository. A command-line override (`-c user.email=`,
`--author`, `GIT_AUTHOR_EMAIL`) is denied because the guard cannot verify it.

## Verification

The `core` CI jobs on Windows run the core's unit tests and its contract suite, the recorded behaviour of
every verb and hook. The `windows-native` job installs the core and the app's screens under Windows
PowerShell 5.1 and PowerShell 7. They use local fixtures and no account or model subscription. The
hook launchers, a live watchman
revival, and Task Scheduler registration are not exercised there.

The checked Windows runner is x64. Native Windows on ARM64 is not yet a verified claim.

An authenticated first shift remains part of the
[first-night safety checklist](first-night-checklist.md#first-night-safety-checklist), because CI can verify Nightshift's host
boundary without pretending to verify an owner's account, permissions, or desktop UI.

---

[Check your first attended run](first-night-checklist.md#first-night-safety-checklist) · [Documentation index](README.md#documentation)
