# Owner knobs

The scaffolded rules file carries every supported key. Optional guards are off until you set them;
the three explicit question-tool entries default to parking so an unattended shift does not wait
for the owner.

The contract is yours too: the shift's `contract.md`, free text that no setting is read from, and the rules file's
`clockOutMessage` are your words. Whether the agent commits and pushes its work is a setting,
`shift.commit` and `shift.push`, not a sentence of the contract: by default it commits, as many
commits as the work calls for unless your contract says, and pushes nothing. Turn `commit` off and
every change stays uncommitted for you to review: the gate releases on ticks, so a shift without
commits still finishes (on Codex it then needs only the `workspace-write` sandbox).

**One file drives them all:** setup copies a ready template to `.nightshift/rules.json` —
clean JSON, yours to edit: the tool-deny map, the guard patterns, the cadences, the watchman's
revival orders, the gate's clock-out text. A waiting plan and the project itself follow that file.
When a shift starts, every setting in force is copied into it; a later edit of the project, the
profile or the settings for all projects does not replace that copy, except a new ban. During a
shift the file itself is guarded: the agents working the night are denied touching it, and a rule
changes only [when you ask](shift-lifecycle.md#change-a-rule-during-a-shift). The env vars below remain as session-start overrides for tests and
one-off exceptions.

**Three ways to change a setting, all equal:** edit the file, ask for the change in plain words in
any conversation, or run `/nightshift:customize`, which
shows every setting, template and catalog entry on one screen with its current and shipped value
and changes only what you name. None of them requires the others.

A path in a setting starts at the workspace. One that opens with `.nightshift/` means the project's records
folder, also where the project keeps it under another name or in another place, so the setting works in
every clone and after a move.

## Where a setting comes from

A setting has one permanent home and one place it may be varied for a single night. Four sources
decide the value in force, in this order:

1. **The built-in default.** What the plugin does when no file says anything.
2. **`.nightshift/rules.json`.** Your permanent answer. A key you wrote is your answer even when
   its value is an empty string or a zero — that reads as `rules`/`permanent`, not as silence.
   One shift may change some settings for itself in its own `.nightshift/shifts/<shift>/rules.json`:
   write only the keys that differ, and each replaces the shared value for that shift and its agents
   alone, a whole block key by key and an array whole. Every other setting comes from the shared file. A
   shift's file that cannot be read stops that shift's guards rather than being skipped.
3. **The shift snapshot**, `.nightshift/shifts/<shift>/runtime/shift-policy.json`. The resolved policy for the shift that
   is armed, written before the gate arms and guarded once it is. It carries the deadline, the
   verification level, the tooling policy, the completion mode, and any elevation the owner
   granted for that shift alone. It is a record, not a second settings file.
4. **Your host's permission boundary**, which is a ceiling rather than a step. Claude Code, Codex,
   Cursor, and Antigravity each decide what the agent may do at all; no Nightshift key lifts that, and an
   organization policy above it stays above it.

`.nightshift/shift-defaults.json` sits outside this order on purpose. It remembers the choices a
composition step would otherwise ask for again — execution mode, hours, tooling policy,
verification profile — and is never itself the source of an effective value. Those four now live
in the `shift` block below. To move a workspace that still has the older file:

```bash
ns shift-policy migrate --dry-run
```

The dry run prints what it would write and touches nothing; drop `--dry-run` to do it. It keeps a
`.bak` of what it read, refuses while a shift is armed, and does nothing the second time. If a
value you set in the rules file disagrees with one the older file remembers, it names both and
changes neither — delete whichever you do not want and run it again.

Some rows are not negotiable by an allowance at all. Protected paths, never-commit patterns, the
expected commit identity, and `forbiddenCommands` come from the rules file alone; a one-shift
elevation allowance authorizes its own category and nothing else. Allowing `containers` does not
lift a `git push` you put in `forbiddenCommands` — the two are separate rules, and a command
blocked by either is blocked.

To see the values in force, with where each one came from:

```bash
ns shift-policy resolve --table
```

Each row ends in its origin — `built-in`, `rules`, or `one-shift` — so a surprising value names
the file to edit. A shift that copied its settings at start prints `own`, `project`, `built-in`,
or `profile` and the profile key. Native Windows runs the same verb: `ns.ps1 shift-policy`.

A waiting plan follows an edit of the project's rules from the next read. A shift that started on
this version keeps the copy it made, and each setting still says where it came from. A new ban in
the project reaches that shift at once: a command it may not run, text it may not commit, a folder
Git never touches, or a permission turned to deny where the shift took the project's answer. A
profile's own allow is not overridden by a later project deny. Loosening a ban does not reach the
shift. Changing a setting on the shift's own page, or asking its agent for another rule, still
holds from the next command. A shift started before this version still reads the project live.
The shift snapshot is frozen for the night. To change your mind during a shift, ask for
[more time](shift-lifecycle.md#give-a-running-shift-more-time) or
[another rule](shift-lifecycle.md#change-a-rule-during-a-shift): `ns extend` and `ns set-rule` change the
snapshot with it. The watchman reads its settings each time it looks at the shift, and `watchMinutes` at
`0` ends its watch.

### Where a setting counts

A setting can be given to the project, to one plan that waits, or to one running shift, wherever something
reads it there. The app offers it in those places alone, and `ns set-rule` refuses it in the others and says
where it belongs.

| It counts for | Settings |
|---|---|
| The project alone | `archive.historyTemplatePath`, `archive.root`, `catalogs`, `conversations`, `disk`, `edgeCases`, `gates`, `planRoom`, `planWarnings`, `receipts.evidence.kindTemplatePath`, `receipts.evidence.kindsPaths`, `retention`, `schedule`, `shift.execution`, `shifts`, `signing`, and the `host`, `model` and `effort` of `agents.coordinator` |
| The project, and a plan that waits | `baselineGates`, `shift.hours`, `shift.isolation`, `shift.prepare` |
| The project, a plan and a running shift | Every other setting of this page |

A plan's own value holds for its shift once it starts. A plan that names no `shift.hours` has no deadline,
and its shift works in a worktree unless the plan sets `shift.isolation` to `none`: the project's values of
these two are for shifts composed in a conversation. A value your files already hold stays as it is, and
`--unset` takes it out. A message the project's rules must have, such as `freshRevivalPrompt`, goes back to
the one Setup writes.

## Editor schema

Editors that honor JSON Schema (VS Code, Cursor, JetBrains) catch invalid names, types, and
values in `.nightshift/rules.json` before a shift. The shipped template sets `$schema` to the
schema file in this repository. If your copy has no `$schema` line, point the editor at
[`nightshift-rules.schema.json`](../plugins/nightshift/config/nightshift-rules.schema.json)
with a workspace setting — it does not change runtime behaviour:

```json
{
  "json.schemas": [
    {
      "fileMatch": ["**/.nightshift/rules.json"],
      "url": "https://raw.githubusercontent.com/orwa-mahmoud/nightshift/main/plugins/nightshift/config/nightshift-rules.schema.json"
    }
  ]
}
```

## Elevation

`elevation` names five categories of command that create system state. Each ships allowed, so
Nightshift adds nothing to what the host itself permits; set a category to `deny` to guard it.
Each carries the `grep -E` pattern the hardhat and the permission preflight both match against,
so the guard and the preflight can never disagree about what a command needs:

| Category | What it covers |
| --- | --- |
| `sudo` | `sudo` and `doas`, including a path prefix and one layer of quoting |
| `containers` | The Docker socket, `DOCKER_HOST=`, and the create-state verbs: `run`, `create`, `start`, `build`, `compose up` |
| `global-packages` | System and global installs — `brew`, `apt`, `dnf`, `winget`, `npm i -g`, `pip install`, `python -m pip`, `cargo install`, `go install`. A project `venv` or `.venv`, and `uv pip`, are not this category |
| `daemons` | Starting or stopping a service: `systemctl start`, `launchctl load`, `brew services start`, `pg_ctl start`, and the database servers. Status and list are not elevation |
| `external-services` | Interactive logins: `gh auth login`, `npm login`, `docker login`, `az login`, `gcloud auth login`, `aws configure`. A list subcommand is not elevation |

**Elevation gates creating system state, never using what already exists.** Connecting to a running
database, calling a local API, and running migrations or tests against your dev stack are not
gated. `docker ps`, `docker logs`, and `brew list` are reads, not elevation; `docker run` is
elevation.

Set a category's `policy` to `deny` to guard it. A denied category can still be lifted for one shift
by a composition step, which records the allowance with its provenance on the shift policy. An
allowance authorizes its category and nothing else: protected paths, never-commit patterns, and the
expected commit identity are never lifted with it. A missing `elevation` object, or a missing
category inside it, allows that category and keeps the shipped pattern.

```json
{
  "elevation": {
    "containers": { "policy": "deny" }
  }
}
```

`forbiddenCommands` remains your own free-form denylist; it is separate from these five categories.

**Hardhat is hardening, not a sandbox.** The patterns match command text. They stop accidental
drift by a cooperative agent; they are not unbypassable isolation, and they are not a substitute
for the permissions your host enforces.

## Tool rules

`toolDeny` uses the exact, case-sensitive `tool_name` reported by each host. A non-empty value
denies that tool and becomes the model-facing reason; an empty value explicitly allows it. An
unlisted optional tool is allowed. “Allows” here lifts this map entry; command, commit, protected
directory, and rules-file guards still apply independently.

The generated file always carries four native question names:

```json
{
  "toolDeny": {
    "AskUserQuestion": "Park the question with a sensible default and continue.",
    "request_user_input": "Park the question with a sensible default and continue.",
    "AskQuestion": "Park the question with a sensible default and continue.",
    "ask_question": "Park the question with a sensible default and continue."
  }
}
```

`AskUserQuestion` controls Claude Code; `request_user_input` controls Codex; `AskQuestion`
controls Cursor; `ask_question` controls Antigravity. They are separate on purpose, so each may have
different wording. Cursor runs no hook for its Questions card, so its entry is the owner's answer
with nothing to enforce it. Keep all four keys present: delete one and that host's question tool reports an invalid configuration instead of
applying an invisible default. Set its value to `""` to allow the question tool.

Cursor's shell tool reports as `Shell` (not `Bash`). Add a `toolDeny.Shell` entry when you want the
same command-map denial on Cursor; the shared command-pattern guards (`forbiddenCommands` and
friends) already treat `Shell` like `Bash`.

The installed host loads its own hook manifest, so the runtime knows which native name arrived.
Setup does not generate or persist a host-specific rules file; keeping all four entries makes one
workspace portable between Claude Code, Codex, Cursor, and Antigravity.

When a rules file lacks one of these keys, Setup offers to add it and adds nothing without your
yes.

Allowing the tool removes the mechanical denial. `clockOutMessage` and `freshRevivalPrompt` still
say “park, don't ask”; owners who want an interactive shift must change those instructions before
arming it too. The agent is told the Questions setting in force.

Any other observable tool can use the same map:

```json
{
  "toolDeny": {
    "AskUserQuestion": "",
    "request_user_input": "Park the question and continue.",
    "AskQuestion": "Park the question and continue.",
    "Bash": "Shell commands are disabled for this shift.",
    "mcp__github__delete_file": "Repository deletion is disabled for this shift."
  }
}
```

Codex reports file edits as `apply_patch`; `Edit` and `Write` are matcher aliases, not the
canonical input name. Use `"apply_patch"` when configuring Codex file-edit policy.

The hook manifests use the documented catch-all matcher. Claude Code sends built-in and MCP
`PreToolUse` calls except host-defined exclusions such as `EndConversation`; see the
[Claude Code hook matcher reference](https://code.claude.com/docs/en/hooks#matcher-patterns).
Codex sends shell, file-edit, MCP, and other local function tools, but hosted tools such as its web
search do not enter the hook path; see
[Codex tool coverage](https://developers.openai.com/codex/hooks#tool-coverage).

JSON does not support comments. The file's `$schema` supplies editor descriptions and examples;
this section is the raw-file reference. POSIX hooks read `toolDeny` from `rules.json` with the
shipped reader; native Windows hooks use PowerShell's built-in JSON parser. Matching stays exact,
and an unreadable or unsupported file fails closed and does not arm. The bound shift session also
cannot use any observable tool to inspect or change `rules.json`; edit it from the owner session
and the next shift tool call reads the change.

| Env var | Effect |
|---|---|
| `NIGHTSHIFT_TOOL_RULES` | Session override for the exact-name JSON map above (rules file: `toolDeny`). Include all four question keys when replacing the map |
| `NIGHTSHIFT_REVIVAL_PROMPT` | your wording for the order a **resumed** conversation gets — default is one line ("you were cut off, continue"), because the thread carries its own context (rules file: `revivalPrompt`) |
| `NIGHTSHIFT_FRESH_PROMPT` | your wording for the **fresh-session** fallback's order — the only rung that starts with no context, so its default points at the punch list (rules file: `freshRevivalPrompt`) |
| `NIGHTSHIFT_GATE_MESSAGE` | your wording for the clock-out gate's DO-NOT-STOP reinjection (rules file: `clockOutMessage`) |
| `NIGHTSHIFT_STALL_WARN` | hold-mode stall warning cadence — warn every N stuck stop attempts (rules file: `stallWarnEvery`; default 3) |
| `NIGHTSHIFT_FORBIDDEN_COMMANDS` | (rules file: `forbiddenCommands`) deny any matching command during a shift — POSIX uses `grep -E` against Bash; native Windows uses .NET regular expressions against the host command string. `git push` keeps pushing yours for the night: each call of `git` is also matched without the options before its verb, so it catches `git -C web push`. Words a command only prints or searches for do not match; `rm -rf\|docker\|terraform` fences the rest. An invalid pattern fails closed and names this env var; fix it in session settings. The rules file is guarded during a shift, so a rule is set or lifted only at your word — never by the agent on its own |
| `NIGHTSHIFT_EXPECTED_EMAIL` | (rules file: `expectedEmail`) during a shift, deny commits whose repository `git config user.email` is not this identity — POSIX and native Windows both read that config. A command-line override (`-c user.email=`, `--author`, `GIT_AUTHOR_EMAIL`) is denied because the guard cannot verify it |
| `NIGHTSHIFT_PROTECTED_DIRS` | (rules file: `protectedDirs`) during a shift, space/pipe-separated dir names never to `git add/commit/tag/remote`. Matching uses the paths Git would write, with `/`; native Windows also normalizes `\` in those Git paths before comparing |
| `NIGHTSHIFT_NEVER_COMMIT_PATTERNS` | (rules file: `neverCommitPatterns`) during a shift, deny a commit whose diff matches this pattern — POSIX `grep -E`; native Windows .NET regular expressions, case-insensitive like POSIX `grep -qiE`. The index is widened to the working tree when the command stages implicitly (`git commit -a`). An invalid pattern fails closed and names this env var; fix it in session settings |
| `NIGHTSHIFT_WATCH` | minutes between night-watchman wakes; `0` disarms it. Unset, the interval is the rules file's `watchMinutes` — shipped as **10** — and an unreadable rules file refuses to arm the watchman rather than guessing. The revival resumes **the shift's own conversation by id** (`claude --resume <recorded session> -p`) — the same recorded conversation id in terminal and IDE history. Before each spawn the watchman advances a process lease, so the recovered process owns observable shift tools and older generations are fenced. An IDE panel already open on that thread cannot auto-refresh while the headless revival appends to it; [reopen the thread instead](how-it-works.md#reopening-a-revived-thread). The watchman degrades per attempt to `claude --continue -p` and last to a fresh `claude -p` in case the conversation itself is what broke. On a codex-owned shift the codex watchman revives with `codex exec resume <recorded session>` and falls back to a fresh `codex exec`. Cursor keeps two conversation stores: the IDE Agent tab records a `conversation_id` under `~/.cursor/projects/.../agent-transcripts`, and `agent --resume` talks only to the CLI store under `~/.cursor/chats`. Never pass the IDE id to `agent --resume` — that is a different chat. The Cursor watchman mints a CLI session on the first IDE death, records it in `.shift-worker`, and `--resume`s that same id on later wakes. The origin IDE tab is pointed at `agent --resume="<cli_id>" --workspace "<abs>"` |
| `NIGHTSHIFT_WATCH_AGENT` | session override for the rules file's `watchAgent`. Empty (shipped) keeps each host's default resume ladder. A non-empty value is the spawn command used on every revival attempt — for example `claude -p` forces a fresh Claude session and skips resume/`--continue`. When `agents.toolSelection` is on for the host and the command starts the host's own CLI or one of its other names, the selection's tool flags are added to it, and a tool setting the command makes itself wins (a `features` or `tools` table is not read: see `agents.toolSelection` under Agents). Codex uses the same key for a `codex exec …` override |
| `NIGHTSHIFT_RECEIPTS_AUTO_COMMIT` | session override for `receiptsAutoCommit`. Shipped **false**: even when Setup created a local receipts git under `.nightshift/`, clock-out and Archive do not commit it — the owner does. Set `true` only if you want the headless `nightshift@localhost` snapshot on every shift end / Archive |
| `NIGHTSHIFT_STALL_MAX` | (rules file: `stallMax`) by default a stuck agent is held and red-flagged in the shift log, never clocked out; set `=N` to clock the shift out after N stuck attempts. |
| `NIGHTSHIFT_NOTIFY_CMD` | (rules file: `notifyCommand`) shift-end ping; runs as unrestricted owner-provided shell with `$NIGHTSHIFT_SUMMARY` set. POSIX uses `sh -c` (e.g. `say "$NIGHTSHIFT_SUMMARY"`); native Windows runs it with `-Command` in a child PowerShell (e.g. `Write-Host $env:NIGHTSHIFT_SUMMARY`). It can access the network if your command does. The watchman rings it too — once per outage — when a dead session could not be revived: the one night event that needs you. A successful Claude revival never pages; after the headless subprocess exits, it lands as a decision on the parking lot, with the thread's resume command and deep links when a session id was recorded. Successful Codex revivals log to `shift-log.md` only. A command that exits non-zero is recorded in `shift-log.md` with its exit status; its output is never kept. The shift waits 20 seconds for it at most, and a command that takes longer goes on by itself |
| `NIGHTSHIFT_ASK_OWNER` | (rules file: `askOwner.enabled`) exactly `1` turns asking by phone on for the session, `0` turns it off; anything else defers to the file. Shipped **false** |
| `NIGHTSHIFT_ASK_OWNER_WAIT` | (rules file: `askOwner.waitMinutes`) whole minutes above `0` a shift waits for a phone reply before its default stands. Shipped **10** |

**Idle window.** `idleWindowMinutes` (shipped **30**, `NIGHTSHIFT_IDLE_WINDOW` for one session) is how long a live session must stay quiet before the watchman stops its process tree and revives the shift. Quiet means a stale pulse, an unchanged transcript or rollout, under a second of CPU across that tree, and no build, test, or browser child. Any of those signals resets the window. Missing or unreadable is 30. Two failed revivals of that session write one parking-lot notice and stop retrying until it is busy again or the next Start.

**Two cadences have no env override.** `watchRetrySeconds` is the space-separated pause list
between revival attempts in one wake (shipped `"30 120"`), and `longUnitWarnMinutes` is `0` by
default — set it positive to have the shift log warn that a live unit has run that many minutes
without progress. It never resets or replaces the stall counter. Edit both in
`rules.json` between shifts.

## Passwords and keys in shared records

While a shift whose records are shared runs, Nightshift replaces a password, key or token in those
records with `…`, at each ticked item and at the shift's end. Nobody is asked. The shift log says in
which file it did so and of what kind, never the value. Records from before stay as they are until
you choose to clean them: `ns share` and **Settings → What your team gets** list each shared file
that seems to hold one, with its kind and line and never the value, and `--clean` writes the ones
you name. Settings, files with signed lines and a shift's raw data are listed and not written
again.

Nightshift looks for common passwords and keys and can miss some. It can also take out harmless text
that looks like one. Checking what goes in before a push stays your job. A secret already pushed must
be changed: taking it out of the file does not take it out of Git's history.

These four settings live in `rules.json` with the project's other settings, so a team shares them.
They are patterns only, written like `neverCommitPatterns`. No setting names a script or a function.

| Key | Default | Values |
|---|---|---|
| `takeOutSecrets` | `true` | `true` takes passwords and keys out of a running shift's shared records. `false` leaves them |
| `useOwnSecretList` | `true` | `true` uses Nightshift's own list. `false` leaves only `alsoTakeOutSecrets` |
| `alsoTakeOutSecrets` | `""` | A pattern for other text to take out, such as `ACME-[0-9]{12}`. Empty adds none |
| `neverTakeOutSecrets` | `""` | A pattern for text that stays although it looks like a secret. Empty keeps none extra |

A pattern that cannot be read is refused when it is saved, in the app and by `ns set-rule`, and the
message names it. A pattern written into `rules.json` by hand that cannot be read is named by
`ns share` while `takeOutSecrets` is true. Nightshift's own list still runs, and that unreadable pattern is not used.

**What counts as progress.** The stall count, the long-unit warning and the watchman read the same
thing: an item worked off, an evidence checkpoint, a new commit on the shift's branch or on the
branch of an agent it handed an item to, merged or not, and anything new an agent wrote in a
receipt, a snag file or the shift log. What the runtime writes itself never counts, and neither does
work on branches the shift does not own. When a worktree or a record cannot be read, the shift log
and Doctor say which one and what to do, and no stop attempt counts as stuck until it can.

Commits made in an agent's own worktree count on any branch, or on none, and the shift log says once
when that is not the branch on its record. A shift that works in the project's own checkout shares it
with people. There, a new commit on the branch the checkout stands on, or on one that continues it,
counts whoever made it. After a switch to another line of work, only commits made in that checkout
since, under the email Git is set to use there, count. A person who commits there under the same email
cannot be told apart from the agent, an agent that commits under another email is not recognized, and
Git has to keep its log of where HEAD was, as it does by default. An agent with no ending on record
whose worktree is gone, and whose branch or process is gone too, is named once in the shift log and
then no longer holds back the stall count.

**Revival after a usage limit.** `watchAfterUsageLimit` (shipped `true`) lets the watchman revive a
shift that stopped on a usage limit: on Codex it waits for the reset time Codex reported, then
resumes the thread; on Claude Code it retries as for any other API error, and also revives a session
whose turn ended at the limit with nothing continuing it. Set it to `false` and the
watchman records the limit, logs it once and stands by for you instead. A missing key reads as
`true`; `NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT` overrides it for a session.

**Longest wait for a usage limit.** `watchLimitMaxWaitHours` (shipped **5**) is how many hours
ahead a usage-limit reset may be for the watchman to wait for it and revive. A reset further ahead,
such as a weekly limit, is not waited out: the watchman records the limit, logs the reset time once
and stands by for you, and it does not revive that limit even once the reset comes closer. A session
that moves again ends the hold. `0` waits for any reset. Missing or not whole hours reads as 5;
`NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS` overrides it for a session.

**Signing** lives in the rules file under `signing`, and is opt-in: with nothing set every action is
recorded unsigned, as before, and `ns verify` still classifies each one. `require` lists action keys
that must carry a verified signature: an unsigned or unverified one is refused, and `ns verify` exits
3 while one does not verify. When Sign what I do is on, `require` asks for the person's own signature:
only their click or their yes counts. `warn: true` reports every unsigned action as a warning. A key signs under the
name it was registered with, the one `ns person` keeps: after you change that name, what you signed stays
yours, and `ns keys register` makes a key under the new one. A signature says who signed, not that the
work is complete; a copy of the project knows only the revocations it has seen.

**Sign what I do** is the person's own setting, off by default, for every project on that computer.
They choose what is signed: answers to decisions, approvals of plans, starts of a shift, reviews of
receipts. It is in the app's Settings, and `ns person --sign on` turns it on. Turning it on uses the
key they hold, or makes one then, with nothing to type. The secret part stays on the computer; the
public part goes into the project so the team can check a signature. Changing it in the app needs
the person's own click; from a command it needs them at their own terminal.
No key is made otherwise, and without one nothing is signed. While it is on, what the person clicks
in the app is signed as them at once. What they say in a chat is signed as them after one yes: the
act is saved, the agent signs that it recorded it for the person, and it asks one question that shows
exactly what will be signed. A yes signs it as the person, for that one act as it was shown; anything
else leaves it as it is. A start is asked about only when the shift runs in the background. What an agent decides is signed by that agent. No work waits for a signature, except
where `signing.require` names the act. A click or a yes shows that the person's key signed it. A yes
in a chat is a little weaker, since another program on the same computer could type it. Where a
host's record cannot show that the message is the person's, the agent's own signature is used:
always on Antigravity, and on Cursor when its record of the conversation holds no line of the person's.

The first key a computer sees for a person is remembered in that person's user folder, beside the
fingerprints they compared, and shown as known since that day, with who brought it in through Git.
That key is trusted unless `signing.confirmedOnly` is `true`. When one of that person's keys vouches
for another, the computer remembers the key no other of theirs vouches for. A later key under the
same name is not trusted by itself: compare its fingerprint, or have a key already trusted vouch
for it. Two keys of one name first seen together, a revoked key, and a recovery registration are
not trusted by themselves. A key trusted as first seen may have been a false one from the start;
comparing its fingerprint with the owner rules that out. Records from before stay unsigned.

**Retention** lives in the same rules file under `retention`, and is not shift-scoped: only
`ns retain-history`, which Nightshift Archive runs, applies it. Cleaner and Organize History never
do. Everything defaults to keeping: `0` or no limit keeps indefinitely.

| Key | Default | Values |
|---|---|---|
| `runtimeLogDays` | `0` | Whole days the logs programs write are kept: the log of scheduled starts, and in each filed shift what its agents' programs printed, its event log and its watchman's log. `NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS` overrides it for a session |
| `archiveDays` | `0` | Whole days a filed shift folder under the current `archive.root` is kept, counted from the shift's recorded end, else the date the folder is named for, else its last change. `NIGHTSHIFT_RETENTION_ARCHIVE_DAYS` overrides it for a session |
| `policies` | none | More limits: `{ "category", "scope", "maxAgeDays", "maxBytes", "maxCount" }`. `category` is `filedShifts`, `runtimeLogs`, `evidence` (one item's evidence in a filed shift), `receipts` (one receipt in a filed shift) or `historyDetail` (one condensed-history file). `scope` is a path pattern under `.nightshift/`, `*` matching any run of characters. `maxBytes` and `maxCount` keep the newest items within the limit |
| `exclude` | none | Path patterns no policy considers |
| `pin` | none | Path patterns always kept |

```json
"retention": {
  "archiveDays": 365,
  "policies": [{ "category": "evidence", "scope": "archive/2025-*", "maxBytes": 500000000 }],
  "pin": ["archive/2025-03-14"]
}
```

Pins and protections come first, then exclusions, then the strictest limit that applies: an item is
a candidate when any applicable limit expires it, and a looser policy never overrides a stricter day
setting. An item that holds a pinned or excluded path is pinned or excluded with it. Retention also
keeps, whatever the limits say, a filed shift with open work or one a live shift files into, one an
interrupted archive needs, anything a kept record links to, a signed action a kept record needs to
verify, a record a kept signed action acted on, a disputed action and the key roster. A value that
cannot be read is named in the preview and keeps everything; rules that do not read remove nothing.

The preview writes nothing and shows storage by category, each candidate with its rule, reason,
size, the records that link to it, Git tracking and whether an export holds it, and each protected
item with why. Removal takes the owner's explicit approval of named candidates: each is checked
again under the site lock, a changed or newly protected one is skipped with its reason, and every
removal and skip is recorded in the archive root's retention log,
`.nightshift/archive/retention-log.md` by default, which also tells a deliberate expiry from a
record that is simply missing. Removal is local: it never runs `git rm` and never rewrites Git
history, so tracked copies stay in history and in other clones. `--export` writes candidates to a
`.tar.gz` with a SHA-256 manifest, verified by reading it back; `--restore` puts one back, checked
against its manifest. If you change `archive.root`, folders under the previous root stay there until
you select that root again. Retention never runs from a hook, start, status, Doctor, or recovery.

**Plan room** lists live under `planRoom` and apply only to the conversation the plan room binds.
`blockedTools` holds tool names, with `*` matching any run of characters (`mcp__slack__*`), and
ships empty. `blockedCommands` is one `grep -E` pattern matched against shell command text; a
missing key means `git (commit|push|tag)`, and an empty string blocks no command. Native Windows
matches it with .NET regular expressions. Hooks read both on every call, so an edit applies to the
next tool call. Everything off the lists runs; the room's edit tools still write only the plan's
own files, and the planning conversation cannot change `rules.json`.

```json
"planRoom": {
  "blockedTools": ["mcp__slack__*"],
  "blockedCommands": "git (commit|push|tag)|npm publish"
}
```

**Plan warnings.** Two warnings about a plan are off unless someone turns them on: `planWarnings.noGates` warns when
a plan has no gates, and `planWarnings.noEvidence` when an item has no evidence. A warning that is on shows on the
plan's page and again when its shift starts, and never keeps the shift from starting. Each person chooses for all
their projects in the app, in Settings, Shifts. A project that says `on` or `off` wins over that; `person`, the
shipped value, leaves it to each person. An item that waits for one the plan does not have, or for one that comes
after it, is always said.

```json
"planWarnings": { "noGates": "person", "noEvidence": "on" }
```

**Conversations.** `conversations.recordDecisions` is `true` unless you change it: a conversation, one that
works a shift too, is told how to record what you decide in it, to write work you put off as a draft, and to write a bug it leaves unfixed
in the snag log. `false` says nothing.

### How much room the Nightshift folder takes

```json
"disk": { "warnAt": 500, "alertAt": 2000, "madeAgain": [], "keepNotTaken": false }
```

The project's Health page shows how much room its Nightshift folder takes, worktrees included.
The figure turns yellow at `warnAt` megabytes and red at `alertAt`. `0` turns that one limit off.
Both `0` turns the warning off. A missing block uses 500 and 2000. The Projects page marks a project
that is over a limit.

`madeAgain` lists the files and folders Git ignores that a command
[makes again](agents.md#a-worktree-whose-agent-was-not-told), by their paths from the repository's top. It
matters only for worktrees whose agent was started by a version that did not say that the folder goes whole;
every other one goes with all its ignored files. `keepNotTaken` set to `true` keeps the worktrees of the candidates a
competition did not take [after the shift is archived](agents.md#what-archiving-leaves).

The whole block is the project's alone: a plan or a shift does not set it.

### Repeated identical failures

```json
"loopGuard": { "warnAt": 6, "stopAt": 0 }
```

When the same tool call fails the same way `warnAt` times in a row, with nothing else done in
between, the shift is told once, in a sentence that names the tool and never the command. What it
does next is the model's call, including trying again. `0` never warns.

`stopAt` is off (`0`) unless you set it. Set above zero, the next request identical to the one
that has failed that many times in a row is refused once, with the reason, and the count starts
again, so the same request runs when it is sent again. A different request is never refused, and
no session is restarted or ended for this.

A streak is one shift, one item and one session. It ends on an edit, any other tool call, a
success, a different input or a different result, a wait or a poll, and a change of item. Reads
are left out: they neither count nor end it. A failure's durations, times and dates are left out
of the comparison, so the same failure reads the same however long it took. Only a fingerprint
and a count are kept, on the computer that runs the session, never the command or its output.
Where a host's events do not let failures be put in order, nothing is counted and work goes on;
Doctor names what each host leaves unseen. The shift log records each warning and each refusal.
A shift's own rules file answers before the shared one.

| Host | What the guard sees |
| --- | --- |
| Claude Code | Every failed call, its id and how long it took. |
| Cursor | Every failed call and its id. |
| Codex | A failed shell command where its payload carries an exit status. |
| Antigravity | No result for a call: nothing is counted. |

### Ask the owner by phone

```json
"askOwner": { "enabled": false, "waitMinutes": 10 }
```

Off by default. When on, a decision that is the owner's to make is still parked as a decision file with its default, and its text is marked `waiting for owner`. The shift sends one phone ping, keeps working on other items, and applies a reply by updating that file. After `waitMinutes` with no reply the default stands, and the text reads `Sent you a notification in the app and waited <N> minutes; no reply, so I went with the default.` The decision stays open for the morning.

Only the shift's own significant calls ping: a data model, public API or behaviour users rely on. Library picks, naming and internal structure never do, and a reply never authorises anything outside the punch list's boundary (publishing, merging, deploying, deleting production data, spending money, a licensing change). The question tools stay denied; the ping replaces them.

This needs a host that reaches your phone and carries the reply back, which today means Claude Code with Remote Control connected; [Setting up your phone on Claude Code](#setting-up-your-phone-on-claude-code) below covers it. Elsewhere, and in a session the watchman revived, decisions are parked as usual. Start reports which case you are in; Doctor reports the setting. `notifyCommand` stays the shift-end ping and is not involved.

### Ask the owner live in the app

```json
"askOwner": { "mode": "ask", "waitMinutes": 10, "onTimeout": "default" }
```

`askOwner.mode` is `default` unless you change it: a decision is parked with its default, and the
default ships. Your answer still counts while the shift is open: it reaches the shift as a message at
its next step, and the shift reworks what the default touched. With `ask`, every decision a shift parks also opens a card in the app, on every
host: its question, its default, Approve, Reject, an answer in your own words, and the time left.
The browser shows its own notification when the app is in the background and you allowed it, and
the phone ping still goes out where the host has one. Your answer is written by `ns decide` and
reaches the shift as a message at its next step.

`askOwner.onTimeout` says what happens to a decision nobody answered in `waitMinutes`:

| Value | What the shift does | An answer that comes later |
| --- | --- | --- |
| `default` (shipped) | Applies its default; the decision stays open for the morning, as it does today. | Reaches the shift as a message and is recorded as a follow-up. |
| `defer` | Leaves the decision undecided and carries on with work that does not depend on it. | Answers the decision. |
| `wait` | Works other items, then waits for you. | Answers the decision. |

The time to answer is kept in the decision's own file, so a reload, a second window or a restart
reads the same deadline. The first answer is the answer: a second window that answers at the same
moment is told its answer did not take effect and shown the one that did, and the same press sent
twice counts once.

Set the three values for a project in Settings, or with `ns ask-owner --mode ask --wait 10
--on-timeout defer`. While a shift is armed only you can change them, as with any rule: in the app, in your own
terminal, or by asking for it in the conversation. One shift can keep its own: Settings lists each shift, and `ns ask-owner --shift
<name> --on-timeout wait` writes only that key to the shift's own rules file.

#### Setting up your phone on Claude Code

Install the Claude app on your phone, sign in with the same account, and turn phone questions on in Setup or Customize. Nightshift then sets `agentPushNotifEnabled` to `true` in `.claude/settings.local.json` in the folder Claude Code was opened in, where it reads project settings (not the workspace or a shift worktree when those differ), and asks you one question before it sets `remoteControlAtStartup` to `true` in your user settings, `~/.claude/settings.json` (`$CLAUDE_CONFIG_DIR/settings.json` when that variable is set). It sets no other key. A yes makes every Claude Code session in every project visible from your phone, from the next session you start. If you say no, `/remote-control` connects one session and `claude --rc` starts one connected.

| `/config` toggle | Setting | Notes |
|---|---|---|
| Enable Remote Control for all sessions | `remoteControlAtStartup` | A `true` counts only in user settings; a `false` in a project's settings turns it off there |
| Push when Claude decides | `agentPushNotifEnabled` | The one phone questions need |
| Push when actions required | `inputNeededNotifEnabled` | Nightshift does not set it, and phone questions do not need it |

The last two are read from any settings file and, when unset, fall back to what your account has saved.

With phone questions on, Start prints one `warn ask-owner-phone` line when either setting is missing or `false` in the files, and Doctor lists the same as facts; Customize offers the fix when you ask it to set up your phone. They report what the files say: a session you connected by hand, or a toggle saved with your account, still works.

With `DISABLE_TELEMETRY` or `DO_NOT_TRACK` set, Claude Code ignores the startup setting until you turn the `/config` toggle on yourself. A session the watchman revived is headless and is never connected, so its questions are parked at once. Turning phone questions off changes neither setting; `/config` turns them off. `NIGHTSHIFT_ASK_OWNER=1` turns the feature on without this setup, and Start's line is how you find out.

## Shift, handoff and archive

Three blocks group the settings that are not guards. They are all optional, and an absent key keeps
the default in the table.

`shift` holds the choices a composition step would otherwise ask for every time, except
`freshSessionAboveTokens`, which Start reads each time it runs.

| Key | Default | Values |
|---|---|---|
| `verificationProfile` | `fast` | `fast` never runs the punch list's gates, `balanced` runs them once before clock-out, `strict` before every tick and once at the end, `custom` is the cadence `verificationEvery` names, or the punch list itself when it is empty |
| `verificationEvery` | `""` | With `custom`, how often the gates run: `3 items` after every three items, `45 minutes` by the clock, and once more at the end. The shift is told when they are due, and the shift's page shows when they ran |
| `hours` | `null` | A whole number of hours for a composed shift, or `null` to be asked. A finite punch list can still end at its last tick with no clock |
| `execution` | `run-direct` | `review-first` shows the composed shift before it runs; `run-direct` starts it. Neither widens what the shift may do |
| `toolingPolicy` | `auto-add` | `existing-tools`, `review-missing`, or `auto-add`. Artifact mode is always `existing-tools` |
| `itemBudget` | `""` | The budget every item gets when it names none of its own, in the words of an item's `Budget:` line. Empty means no limit |
| `isolation` | `none` | For a shift composed in a conversation; one started from a plan has a worktree of its own unless the plan's own settings say `none`. `none` works in the work target itself, and Start warns when that work target has uncommitted changes. `worktree` gives each shift its own git worktree and branch: the owner's checkout, index and uncommitted edits stay untouched, and ignored files such as `.env` are absent unless listed in `copyIn`. Artifact mode ignores it |
| `prepare` | `""` | One command run in a new shift worktree before the first item, such as `pnpm install --frozen-lockfile`. A failure stops Start and arms nothing |
| `prepareBuilder` | `""` | One command run in each Builder's worktree in place of `prepare`. Both run with `NIGHTSHIFT_BUILDER_INDEX` (0 for the Coordinator, a number of its own for each Builder), `NIGHTSHIFT_ASSIGNMENT`, `NIGHTSHIFT_ITEM` and `NIGHTSHIFT_REPOSITORY`, so each can have its own ports, databases and caches, and may name what they made in the file `NIGHTSHIFT_RESOURCES` names, a line for each |
| `teardown` | `""` | One command that takes away what the preparation made, in the same worktree with the same variables: when the work is integrated, when the shift ends, stops or is archived, and when a start fails part way |
| `copyIn` | `[]` | Ignored files, relative to the work target, copied into a new shift worktree, such as `.env.test`. Nothing else ignored is copied. Where a shift works in several repositories, a path that starts with a repository's name or folder is that repository's file, and any other is copied in each repository that has it |
| `commit` | `true` | `true`: the agent commits its work, as many commits as it judges unless the contract says. `false` leaves every change uncommitted in the work tree for you to review |
| `push` | `false` | `false` keeps every commit local; the agent pushes only where an item says to. `true` pushes the shift's commits to the branch's remote as they are made, never with force |
| `fixBugs` | `true` | `true`: the agent fixes every bug it finds on the way and records it in the snag log with its fix. `false` keeps it to what was asked: a bug outside the shift's own work is written in the snag log, stays open there for you, and its code is not touched. A bug in the shift's own work is fixed either way |
| `autoRemoveMergedWorktrees` | `true` | `true` deletes a Builder's worktree [whole](agents.md#worktrees-leave-by-themselves) once its item is ticked and its work is reviewed, merged in every repository and checked, and the shift's own at Archive once a branch holds its commits, no file is only there and no program runs from it. The [build output](agents.md#worktrees-leave-by-themselves) of a finished shift's worktree goes a day after the last build. `false` keeps them all. Branches, commits, receipts, reviews and votes stay either way, and `teardown` runs either way |
| `recordComputerUse` | `true` | Records what the shift [uses of the computer](app.md#what-a-shift-uses-of-the-computer): its memory, processor, disk and agents at work. `false` records nothing, for the project or for one shift with `ns set-rule shift.recordComputerUse false --scope shift`. A change holds from the next sample |
| `worktreeRoot` | `.nightshift/worktrees` | The folder that holds shift worktrees, relative to the workspace |
| `freshSessionAboveTokens` | `150000` | How many tokens the conversation Start runs in may hold before Start offers, before anything else, to start the shift in a fresh session: in the background, or in a new chat when no worker can be started in the background or it would stop at its first prompt, as Codex's own worker may. Start reads the size from the host's own record of the conversation, on Claude Code and Codex. `0` never offers. Read each time Start runs, so a shift's policy keeps no copy |

A new workspace verifies nothing, because the gates a new owner has not written yet should not fail
a shift. Set a profile once you have commands worth running.

A plan keeps how its own shift works in its own `rules.json`, beside its `contract.md`, never in the
plan's text. The app's plan page and Start window write it, and so does `ns plan-settings`:

```bash
ns plan-settings --plan "Night work" --checks "after every 3 items" \
  --questions "ask, wait 10 minutes, then use the default" --length "5 hours" \
  --commit "leave uncommitted" --push "do not push" --bugs note
```

`--checks` is `never`, `once, at the end`, `after each item`, `after every N items` or `every N
minutes`. `--questions` is `use the default and go on`, or `ask, wait N minutes, then` one of `use
the default`, `leave it open and go on` and `keep waiting`. `--length` is `no limit` or a number of
hours, after which the shift starts nothing new. `--commit` is `commit` or `leave uncommitted`, and
`--push` is `push` or `do not push`. `--bugs` is `fix` or `note`. `project` takes the plan's own choice off. A setting
the plan leaves out keeps the project's. Start moves the file with the plan, so it is that shift's own
rules file and the project's rules and other shifts stay as they are; the length becomes the shift's
deadline. The same file records the plan contract and plan item template the plan started from:

```json
{
  "plan": { "contract": "recommended", "itemTemplate": "recommended" },
  "shift": { "verificationProfile": "custom", "verificationEvery": "3 items", "hours": 5 },
  "askOwner": { "mode": "ask", "waitMinutes": 10, "onTimeout": "default" }
}
```

Every setting of this page has a screen in the app: the project's under its Settings tab, a plan's
in its Checks and settings part, and a shift's in its Settings section. Each offers the
settings that have an effect there, the ones people change most first and the others under More
settings. One that counts only with a choice shows under it while that choice is made. A setting
shows its value, whose value it is and a way back to the project's or the built-in one; a plan or a
shift starts from the project's settings, keeps a change for itself alone, and shows which ones
differ. A running shift takes a change of its own from its next step on; a change of the project
reaches it only when it is a new ban, or when the owner applies a profile. Its length is its
deadline, moved where the deadline is shown or with `ns extend`. A shift that has ended shows the
values it worked by.

While the shift works, the agent is told the settings in force, read from the rules and the deadline
at that moment, Commit, Push and Bugs among them: with each item, as `ns punch-list next` prints them, when its work on the shift
begins, and as soon as one changes, such as a deadline moved with `ns extend`. The shift log records
the settings at the start and each change, with its time.

### Profiles

A profile is an entry of the `profiles` catalog. Every line is optional. A line it leaves out
stays as the project has it. A profile can hold one section or several. It holds no text of its
own for a catalog entry it names, so a change to that entry reaches every profile that names it:

```text
# Careful — our own receipt, no containers

Plan item: recommended
Plan contract: recommended
Receipt: careful
Morning report: recommended
Checks: languages/rust
Checks run: after each item
Skills: with personal/charts
Brainstorming: none
Evidence: lines, check report
Review: after evidence
Commands it may not run: `git push`
Text it may not commit: `(api[_-]?key|secret|password)`
Folders Git never touches: `.aws .env`
Sudo: deny
Containers: deny
Global packages: project
Daemons: project
External services: project
```

The sections stand in two groups: for the plan (`Plan item:`, `Plan contract:`, `Checks:`,
`Skills:`, `Brainstorming:`, `Evidence:`, `Review:`) and for the shift (the rest).

| Line | Values |
|---|---|
| `Plan item:`, `Plan contract:`, `Receipt:`, `Morning report:` | The key of an entry of `plan-items`, `plan-contracts`, `receipts` and `morning-reports`. A line left out stays as the project has it |
| `Checks:` | The key of an entry of the gates catalog, such as `languages/rust`. A plan whose gates name none takes that entry's item gate when it is made or takes the profile: its commands, or a line that names the entry when its words depend on the project. A plan that names its own checks keeps them |
| `Checks run:` | `never`, `once, at the end`, `after each item`, `after every <n> items`, or `every <n> minutes` |
| `Skills:` | The skills the shift's Coordinator works with, as `with SOURCE/KEY` for each, the same words as `ns plan-new --skills`. A plan made with the profile, or that takes one later, takes them; skills the plan already names stay, one switched off by hand stays off, and choosing another profile does not take skills off |
| `Brainstorming:` | `none`, or one or more of `edge-cases`, `pre-mortem`, `ordering` and `research`. The plan room does not ask again what the profile answers |
| `Evidence:` | `none`, `lines`, or `lines` with `check off`, `check report` or `check block`. A check named here is written into the plan's own rules as `receipts.evidence.check` |
| `Review:` | `none`, `after evidence` or `without evidence`, each optionally followed by who reviews, such as `without evidence, codex`. A review that names who writes the plan's `Review:` line when it has none |
| `Commands it may not run:`, `Text it may not commit:`, `Folders Git never touches:` | Patterns and folder names in backticks. These add to what the project already keeps. A profile never takes away something the project keeps |
| `Sudo:`, `Containers:`, `Global packages:`, `Daemons:`, `External services:` | `allow`, `deny`, or `project` to leave the elevation category to the rules. A line left out stays as the project has it |

A project chooses one with `plan.profile` in its rules file (`ns set-rule plan.profile <key>
--scope project`); a plan chooses its own with `ns plan-new --profile` or `ns plan-settings
--profile`, kept beside its contract and item template. The plan keeps a copy of that profile
whole. Changing or deleting the catalog entry later changes no plan already made, and no shift
started from it: a change reaches new plans, and others only when the owner applies it.
`ns profile-review --profile <key>` shows what would change in each waiting plan, running shift
and paused shift made from it whose copy is not already the catalog entry; `--apply plan:<key>`
or `--apply shift:<name>` writes it there. What was changed by hand stays, and is named. On a
waiting plan, apply also brings the gates, skills and contract the profile now picks when those
are still what the last copy put there. A shift that has ended is never changed. The plan
still says which profile it was made from, and everything copied can be changed on the plan until
it runs. What the project itself sets is not copied into a waiting plan. A plan made before the
copy keeps only the profile's name and still reads the catalog. A plan's profile answers first,
then the project's profile, then the project's own rules. A plan's or a shift's own setting
answers over every profile. What a profile holds answers before the project's own setting. What
it leaves out is the project's. What the project forbids is added to, never taken away. When a
waiting plan has no profile, the app's Start asks whether to choose one and lists the profiles
there are. **No profile** is an answer too: no profile is laid over the shift, and what the owner
set on this plan itself stays in force. A plan that has a profile starts without that
question. Choosing one copies it into the plan; what was set on the plan by hand stays. The
profile's skills are switched on for the plan's Coordinator; those the plan already names stay,
one switched off by hand stays off, and choosing another profile does not take skills off. A start
nobody watches, scheduled or from the command line, never waits for the question and goes on
with no profile of the plan's own. The profile in force picks the plan contract and plan item template a new plan is
offered first, the skills and plan-room answers a new plan takes, the receipt template an item
follows when it names none and `receipts.templatePath` is empty, and the sections of the morning
report when `handoff.sections` is empty. Its permissions
answer over the project's `elevation` policies, and a policy the shift's own rules or member
settings state still answers over them. With no profile chosen, each catalog's `recommended` entry
is in use and the rules alone give the permissions. The shipped `recommended` profile picks the
shipped entries and leaves every permission to the project. The other shipped profiles each hold
only their own sections: No checks, Checks at the end, Checks on every item, No push, Own branch
only, and No secrets in commits. The app's Settings page makes, renames, hides and deletes
profiles, changes what each picks, and chooses which projects use each one. When a profile names
an entry its catalog does not hold, the recommended one is used and the person is told: on the
profile in Settings, on standard error when a plan starts, in the item's start notice for a
receipt template, and at the top of the morning report for its sections.

Who works the shift is kept there too, set on the plan's page or with the same command:

```bash
ns plan-settings --plan "Night work" --main "claude model opus effort high" \
  --builders "at most 3 at once: 2 × cursor model grok; 1 × codex"
```

`Main` is the Coordinator: the agent the shift starts on when the command names none. `Builders` is
how many may work at the same time and, after the colon, which agents they are; `none` works alone.
The Coordinator works too, beside them, unless `--coordinator` is `directs only`: then it
hands out, merges and checks, and its turn may end while as many Builders work as the plan allows.
`--commits coordinator` leaves Builders' edits for the Coordinator to commit once they are reviewed.
An item's own `Touches:` line names the files it changes, so items that share none can be worked side
by side. A plan written before its settings were kept beside it may still say `Checks:`,
`Questions:` and `Length:` in its text: Start reads them, and the first change from the app or
`ns plan-settings` moves them into the plan's own rules.

`baselineGates`, at the top level of `rules.json`, defaults to `false`. Set it to `true` and Start
runs each command of the gates once in the work target before arming: a green gate is reported, and a
red one is a warning recorded in `shift-log.md` as red before the shift, so it is not read as a
failure of the night's work. The shift still arms.

### Shift worktrees

With `isolation` set to `worktree`, and for every plan that does not set it to `none`, Start adds `<worktreeRoot>/<shift-id>` on a branch named
`shift/<date>-<shift name>` from the work target's current commit, copies the `copyIn` files, runs
`prepare` there, and records the worktree as the shift's work target, so hooks, gates, receipts,
Status and a revived session all follow it. A session that already runs in a linked worktree of the
work target, as a host-made worktree does, is used as it is. The morning page names the branch, what
it changed, and the command that merges it; merging stays yours. Archive deletes the shift's worktree
once a branch holds its commits, no file is only there and no program runs from it. It never deletes the branch. Builders' worktrees
[leave by themselves](agents.md#worktrees-leave-by-themselves) during the shift, unless
`autoRemoveMergedWorktrees` is `false`. In a workspace of
[several repositories](repositories.md#branches-and-worktrees), each repository has a worktree of its own. Hunt and Start can set `isolation` for one
shift through its policy.

### Item budgets

An item may carry its own limit as a sub-bullet, and `shift.itemBudget` covers every item that names
none:

```text
  - Budget: soft 30m / 1M tokens, hard 45m / 2M tokens
```

Each level is optional, and each takes a time (`45m`, `1h 30m`, `90s`), a token count (`500k tokens`,
`2.5M tokens`), or both. Time is working time on the item across every session; tokens are input plus
output. A reading the host does not give never trips a limit. A soft limit tells the agent once to
finish the item; a hard limit allows only wrap-up and closes the item as stopped (`- [-]`), never
ticked. [Item budgets](item-budgets.md#item-budgets) walks through both.
`ns shift-estimate --items N` suggests a budget from your own past receipts.

`handoff` is the morning receipt — presentation only. It never decides whether a check ran, and it
cannot turn an unavailable check into a passed one.

| Key | Default | Values |
|---|---|---|
| `enabled` | `true` | `false` writes no page and leaves the ledger, the archive and the shift log exactly as they are |
| `view` | `owner` | `owner`, `reviewer`, `release`, `artifact` |
| `language` | `auto` | Follows the language of the conversation that ran the shift. Paths, commands and identifiers are never translated |
| `detail` | `concise` | `concise` or `detailed` |
| `sections` | `[]` | Any of `shift`, `usage`, `items`, `review`, `interruptions`, `parked`, `snags`, `baseline`, `changed`, `architecture`, `unsupported`, `next`, in the order you want them. Empty means the built-in order for the view; [the morning receipt](morning-receipt.md) says what each one holds |
| `templatePath` | `""` | A Markdown template, relative to the workspace. It carries wording, never policy |

`handoff.enabled` and `receipts.enabled` are separate switches. What each combination writes under
`.nightshift/shifts/<shift>/receipts/`:

| `receipts.enabled` | `handoff.enabled` | Written |
|---|---|---|
| `true` | `true` | Item receipts, the index, and the morning receipt, which the index links |
| `false` | `true` | The morning receipt alone. No item receipt or index, and no usage is measured, so the page has no Time and tokens section, its items are unlinked, and Review first lists each commit on its own line |
| `true` | `false` | Item receipts and the index; no morning receipt |
| `false` | `false` | Nothing |

The work contract, the shift log, the parking lot, the snag log, the ledger and the archive are kept
under every combination.

`receipts` is the shift's record — one file per punch-list item under `.nightshift/shifts/<shift>/receipts/`,
plus a runtime-written index. It never reaches a public commit message.

| Key | Default | Values |
|---|---|---|
| `enabled` | `true` | `false` writes no receipt files. Punch status, real outputs, continuity and your selected verification are all still kept |
| `progressMode` | `time` | `completion-only` writes the receipt once, at the end. `time` updates it after `progressMinutes` of work on that item, `tokens` after `progressTokens`, `either` at whichever comes first. Works whatever `usage` and `duration` say: `tokens` and `either` use the time cadence while token usage is off or the host reports no counter |
| `progressMinutes` | `20` | Minutes of work on the current item before an update is due. Checked when a tool returns, so it never interrupts a running command |
| `progressTokens` | `100000` | Tokens of work before an update is due. A starting value to tune, not a host limit |
| `usage` | `when-available` | Record the tokens each item cost, from the numbers your host already exposes. `off` records none, and the receipt and index say `off`. Input, output, cache reads, cache writes and reasoning output are reported separately by name; a dimension the host does not report reads `unavailable`, never zero, and one it has no concept of is left out. Controls tokens only: the Time table and the progress cadence have settings of their own |
| `duration` | `on` | Record how long each item took: the Time table and the Working column of the Sessions table. `off` writes neither, and they say `off`. Controls time only |
| `templatePath` | `""` | A Markdown template for each item receipt, on the same terms as the handoff template: wording only |
| `evidence.default` | `""` | Evidence every item should carry when its own `Evidence:` line says nothing, such as `before/after screenshots for UI items`. Empty asks for none |
| `evidence.fileMap` | `off` | `on` writes, at each tick, the item's changed files as a tree in its receipt and the whole shift's in `.nightshift/shifts/<shift>/receipts/shift-map.md`, built from git |
| `evidence.architecture` | `on` | Keeps one Mermaid diagram of the components the shift touched, `.nightshift/shifts/<shift>/receipts/architecture.md`, written by the first item ticked and updated by a later item that changes the structure. `off` keeps none |
| `evidence.ownPictures` | `on` | The agent looks at the database diagram Nightshift draws, and at its own Mermaid architecture diagram, and draws a better picture where that one does not explain the change. The picture is shown first, and the table it was drawn from stays one link away. It costs tokens and time; `off` always shows the drawn diagram |
| `evidence.commands` | `off` | `on` lists what ran for each item on a page of its own, `.nightshift/shifts/<shift>/receipts/<item>/commands.md`, and the receipt links it. `off` writes no list |
| `evidence.check` | `off` | What a missing named evidence file does to the tick. `off` leaves the tick alone. `report` lists each missing file on the receipt and the morning receipt, and the tick stands. `block` counts that ticked item as open until the files are present |
| `evidence.review` | `off` | `on` means the agent opens the evidence it produced, compares it with the item and its catalog entry, fixes it, and says in the receipt what it saw. It never affects the tick |
| `evidence.unavailable` | `""` | What happens when the evidence cannot be produced. `hold` closes the item as stopped. `park` records the decision and keeps working. `note` ticks the item and the receipt says why. Empty means `hold` when `check` is `block`, and `note` otherwise |

With every `evidence` setting off and no `Evidence:` line on an item, receipts are exactly as they
would be without these settings. A shift policy can turn any of them on for one shift.

<a id="workers"></a>

## Agents

`agents` records the Coordinator, the Builder and the Reviewer: a host, a model, an effort, and an
ordered fallback for each. [Agents and competitions](agents.md#agents-and-competitions) says what each role
does. An empty string records nothing for that field, and a launch that reads
the role and finds an empty model or effort passes no flag for it, so the CLI keeps its own default.
The shift's own `rules.json` is read first, then a member file selected with `--settings`, then the
team's `rules.json`. `start-agent` uses an explicit `--model` or `--effort` in place of the model
and effort this block records.
[Commands](commands.md#models-effort-and-which-hosts-are-installed) is the flag spelling, and
[one shift, three roles](../plugins/nightshift/skills/nightshift/references/shift/agents.md#one-shift-three-roles)
is a filled example.

| Key | Default | What it records |
|---|---|---|
| `host` | `""` | One of `claude`, `codex`, `cursor`, `antigravity`; for a Builder and a Reviewer also a name under `agents.custom`, with `model` and `effort` left empty |
| `connection` | `""` | One of the host's connections, such as a second account; empty is its default one |
| `model` | `""` | A model id from `ns hosts` for that host |
| `effort` | `""` | An effort, in that host's own spelling |
| `fallback` | `[]` | Later choices, in order. Each entry has its own `host`, `model` and `effort` |

`agents.coordinator` is the role the resolved table shows for the shift. `ns start-shift` starts the
host its own `--host` names, with one of its connections as `claude/work`; `--model` and `--effort` there apply to the headless agent
`--background` starts. The watchman reads `agents.coordinator.fallback` when that host cannot
continue, walks it forward, and starts the next entry. An entry with an empty host, or a host other
than the four names, is skipped. When the host that owns the shift is absent from the list, the
first remaining entry is next. When that host is the last remaining entry, revival stays on it.
[Moving the coordinator](how-it-works.md#moving-the-coordinator) is the wait, the two failed
revivals, and the notice the move leaves.

`agents.fallbackAfter` is how many tries in a row may fail before the coordinator moves along its
fallback, a launch that fails at once and a revival the host refuses alike: shipped `2`, `1` moves on the first, `0` turns it off, including for an
error the host reports as final. A network error is left out of that count. The project, a plan
and a shift may each set it, as they set the other `agents` fields. `agents.cooldownMinutes`,
shipped `30`, is how long the destination left is not tried again. Each fallback entry may also
name a `connection`, a provider connection of its host, which runs with that connection's own
settings.

`agents.coordinator.waitMinutes` is how long that wait is. The shipped value is `20`. A missing
value means 20. `0` moves as soon as the limit is seen. The watchman reads it live, so a shift's file
that sets only this integer replaces the team's wait for that shift.

`start-agent` reads `agents.builder` for a model or effort the command omitted. `start-agent
--review` reads `agents.reviewer`. Without `--host`, the item's
line, its character's preferred agent and then the recorded host decide, and the Coordinator's own host last.
The Coordinator starts the next Builder or Reviewer from that role's `fallback`. The watchman walks only the
Coordinator's list.

`agents.custom` names agent CLIs you added. The name is the key: it starts with a letter or a
digit, and the rest is letters, digits and hyphens. A plan, a contract or a `Builder:` line may say
that name and nothing else. A `Builder:` line that is only the name hands the item to that CLI. The
launch is the entry's `command` template alone, split on whitespace, with `{prompt}` and
`{workdir}` replaced as text inside each word afterwards, so a prompt that contains spaces stays
one argument when `{prompt}` is its own word. Both placeholders have to be present. The first word
is the program on `PATH`. The template is not passed to a shell. `--model`, `--effort` and extra
arguments are refused on that launch.

`usage` is optional. With it unset, a receipt says tokens were unavailable. `usage.format` is
`json-line`: the last JSON line of the agent's output. `usage.inputTokens` and
`usage.outputTokens` are dotted fields of that line, such as `usage.input`. A field that is missing
is left unread. It is never stored as zero.

A custom agent runs as a Builder, a Reviewer or a Judge. It is started with `ns start-agent --item <id>
--custom <name>`, plus `--review` when it should review. It gets no Nightshift hooks, no lease, no
gate and no revival, and a custom Builder works in a worktree of its own. `ns hosts` lists each one after the built-in
hosts, with the command's first word and whether that program is on `PATH`.

`agents.toolSelection` names the tools a background worker starts with, for the hosts that can
select them: `claude` and `codex`. An entry that `ns schedule --at` prints starts
a session of the host's own, which keeps every tool; a worker the watchman revives in its place, or
one that a plan's schedule record starts, gets the ones named here. Each host has
`enabled`, shipped `false`, and `tools`. While
`enabled` is `false`, the worker keeps every tool its host gives it. For `claude`, `tools` names
built-in tools, such as `Bash`, `PowerShell`, `Read` and `Skill`. Claude Code ignores a tool name it
doesn't know, without a warning (`--tools=Bash,Skill,NoSuchTool` gives a session with `Bash` and
`Skill`). Nightshift compares no name with the tools Claude Code has, and checks that `Skill`,
`Bash` and `PowerShell` are on the list, since a `claude` worker cannot run without them. Keep `Write`
and `Edit` on it as well when an item has a hard budget: once that is spent, a worker can write the
item's receipt and its box with those two alone.
`ns set-rule` and the settings screen refuse a change that leaves `Skill`, `Bash` or `PowerShell`
off the `claude` list, or that turns the `claude` selection on while its list leaves one of them
out; a change that leaves the list as it was, such as a change of another rule, is not held up by
it, nor is taking a shift's or a plan's own list off while the selection is off, which goes back to the
list below it. A change of the project's rules is checked in every armed shift as well: one that would
leave a shift's selection on with a list that leaves one out is refused, and the refusal names the
shift. While the selection is on and its list leaves one out, `ns start-shift` refuses to start.
`ns doctor` names the list in the team's `rules.json` when that file turns the selection on and
states no list, or a list that leaves one out. A rules file edited by hand during a shift can still leave
one out at a launch where nobody can be asked (`ns start-agent`, the watchman's move to a fallback
host, a revival): the worker is then started with it added, the shift log says so once, and the
morning receipt names it. For `codex`, `tools` names the tool families the worker keeps:
`web_search`, `view_image`, `subagents`, `update_plan`, `request_user_input`, `apps`,
`image_generation`, `goals`, `sleep_tool` and `tool_suggest`, each turned off when it is not
listed. An empty `codex` list turns all ten off. The shell is never
turned off and file edits have no switch, so they stay, and anything else Codex offers stays as
Codex sets it: with all ten off, Codex 0.179.0 still lets a worker on some models read what MCP servers
share, read the time or send the user a message. The tools of your own MCP servers stay on both. In the team's `rules.json`,
`ns doctor` also names any word on a `codex` list that is none of the ten, and a block under `agents.toolSelection`
whose key is neither `claude` nor `codex`, such as a misspelt `claud`. The shift's own `rules.json` is
read first, then a member file, then the team's, and a list replaces the one below it whole. The
setting is read at every launch, so a change reaches the next worker started, during a shift too.
A Codex conversation that the watchman wakes where it is open keeps the tools it has there.
Arguments you pass after `--` win at the launch they are passed to: your own `--tools` replaces the
`claude` list, and a `codex` setting that turns a family on, such as `--enable apps` or
`-c features.apps=true`, keeps that family on. A revival gets no words after `--`, so it is handed the
rules' choice. A feature table, such as `-c 'features={apps=true}'`, is not read this way: Codex takes
it in place of its whole feature table, and Nightshift still turns off the families it names. A
`tools` or an `agents` table, such as `-c 'tools={update_plan={enabled=true}}'` or
`-c 'agents={enabled=true}'`, is not read either.

## Catalogs

Every catalog — shifts, evidence entries, quality-gate stacks, edge-case packs, receipt templates,
plan items, plan contracts, morning reports, profiles, priorities and tags — takes the owner's own entries the
same way. A catalog is a tree of Markdown entries in each of these places, highest
precedence first:

1. this project: `.nightshift/catalogs/<catalog>/`
2. the folders this project's `catalogs.<catalog>.paths` names, in the order given
3. the folders you named for every project, in the order given
4. your own entries, for every project: `$XDG_CONFIG_HOME/nightshift/catalogs/<catalog>/` on POSIX
   (`~/.config` when unset), `%APPDATA%\nightshift\catalogs\<catalog>\` on Windows
5. the ready-made entries that come with Nightshift

Places 3 to 5 are one set for every project. A project holds an entry only when it was changed for that project
alone, and a project set up later copies nothing.

The ready-made entries are kept once for each user account of a computer, beside your own, whichever agents
Nightshift is installed for. The newest version's are used: an update brings its own, an older install does
not put earlier ones back, and your own entries are never touched.

Every place holds the same tree. Folders group entries, to any depth, and a folder's `README.md`
names its group. An entry is <name>.md, or a folder `<name>/` holding general.md with one more
file per concern beside it. An entry's key is its path below the catalog folder, such as
`languages/php/laravel`, and a name is lowercase words joined by hyphens. An entry at the top
level is keyed by its name alone.

An entry replaces a lower one at the same key, and `ns catalog-index --catalog <catalog>` names the
source that won and the ones it replaced; `--groups` lists the folders. A key can be written by
its last segments when one entry alone ends with them, so `php/laravel` names
`languages/php/laravel`, and `ns catalog-index --catalog <catalog> --resolve <key>` answers with
the nearest entry above when the catalog holds none at that key. `ns migrate-state` offers to move
each top-level entry of yours, in the project and in your user folder, into the folder its name or
title matches, and names each one it leaves in place. Customize starts an entry from the template in force
(`ns catalog-index --catalog <catalog> --template`), in your user folder for every project or in this project
alone, and `ns catalog-index --catalog <catalog> --check-draft <file>` checks what Nightshift reads
from it. The
template is a starting point; an entry may use any headings.

`ns catalog` makes each change to the two folders that are yours to write: the team's, in the
project, and your own, in your user folder. It makes and moves folders, moves an entry, copies
the entry in force so you can change it, starts one from the template, and saves a text only
after the check passes. `ns catalog hide --catalog <catalog> --key <key>` takes an entry, or everything under a
folder, out of what `ns catalog-index` lists: in this project for the team, or with `--for me` for you in every project. The
keys are kept in a `.hidden` file in that folder, one a line; the entry stays where it is and
`ns catalog show` brings it back, by the key that was hidden: the entry, or its folder. A shipped entry cannot be deleted, only hidden. The app does all
of this with the same command: profiles in Settings, every other catalog on the Catalogs page.

The Catalogs page is the set for every project, and a change made on it is for all of them. What one project
keeps for itself is under **Catalogs** in that project: its own entries, folders and template, and what it
hides. **Everything it reads** shows the whole set there. Changing an entry in a project asks whether the
change is for all your projects or only this one, and **Use the shared one again** gives a project's own
version up.

When projects hold copies that say the same as the common entry, or the same as each other, the page offers to
keep one for all your projects and remove the copies. Folders and templates that projects set are offered the
same way when every project that sets one agrees. A copy a team gets through Git starts unselected, and what
differs is named and stays. `ns migrate-state` makes the same change for
[one project](migrate.md#copies-from-the-catalogs).

Folders of more entries, and the template a new entry starts from, are set for every project under **Your
folders** on the page, or with `ns catalog add-folder`, `drop-folder` and `template`. A path is written in full
or from `~`. A project can add its own in `rules.json`:

| Key | Default | Values |
|---|---|---|
| `catalogs.<catalog>.paths` | `[]` | More folders of entries. Each entry is a path relative to the workspace, an absolute path, or a path starting with `~`. Empty means none. The first folder wins when two of them hold the same key |
| `catalogs.<catalog>.template` | `""` | The owner's template for a new entry, the same kinds of path. Empty uses the one set for every project, or the shipped one |

A project's folders are read beside the ones for every project, and its template is used in place of theirs.
The app sets both under **Catalogs** in the project: a folder is added by picking it, shows the entries it
brings or why it brings none, and is taken off again.

`<catalog>` is `shifts`, `evidence`, `gates`, `edge-cases`, or `receipts`. The keys and folders an earlier
version read — `receipts.evidence.kindsPaths` and `kindTemplatePath`, `gates.stacksPaths` and
`stackTemplatePath`, `edgeCases.packsPaths` and `packTemplatePath`, and `.nightshift/evidence/kinds/`,
`.nightshift/gates/stacks/`, `.nightshift/edge-cases/packs/` — are still read, and Doctor names
where each lives now.

Token usage and working time are measured by the hooks from each host's own records, never
estimated by the agent. [Receipts and token usage](receipts.md#token-usage-is-measured-by-the-runtime)
explains where each host's figures come from.

### When the gate repeats itself

Every turn that ends with work still open is blocked, and the reason goes back into the
conversation. That does not change. What can change is how often the whole message is repeated: a
model ends turns to narrate — "gate green, committing" — many times per item, and each block was
re-injecting a message it had read a few calls earlier.

`clockOutReminderMode` is the switch. `full`, the default, sends `clockOutMessage` every time —
today's behaviour exactly. `changed-only` sends the whole message when something moved and the one
line in `clockOutReminder` when nothing did.

Something moved means: a box was ticked, an item changed, a stop-work order appeared, the deadline
passed, or the stall guard started warning. **Anything the gate cannot be sure about also counts as
moved** — the first block of a shift, a missing or unreadable comparison file, a compacted
conversation, and `clockOutReminderLimit` short lines in a row all send the whole message again.
The block itself is never skipped and its reason is never empty.

On Claude Code, Codex and Cursor a compaction is detected and sends the full message next time.
Antigravity exposes no such event, so there `clockOutReminderLimit` is the only reset — which is why it
exists.

| Key | Default | What it does |
| --- | --- | --- |
| `clockOutReminderMode` | `full` | `full` repeats the whole message on every block. `changed-only` shortens the ones where nothing changed. |
| `clockOutReminder` | a one-line reminder | The short line. `{item}`, `{open}`, `{ticked}` and `{total}` are filled in; drop any of them and your sentence stands. |
| `clockOutReminderLimit` | `10` | How many short lines may follow one another before the whole message is sent again regardless. |

`recovery` chooses how the watchman launches a replacement session. Nightshift never changes
host permission settings or adds bypass flags.

| Key | Default | Values |
|---|---|---|
| `launchScope` | `host-default` | `inherit-recorded-scope` restores a recorded `read-only` or `workspace-write` Codex sandbox. Missing or unsupported scopes refuse recovery. `host-default` adds no permission arguments and uses the owner's independently configured host permissions. The legacy `host-grant` value refuses recovery |
| `tellAfterDeaths` | `3` | Deaths in a row of one cause, with no item finished in between, before the person is told once on the shift's page and through `notifyCommand` when one is set. A revival that takes does not clear the count. A finished item or another cause starts it again. `0` turns telling off. The project, a plan and a shift may each set it |

`host-default` does not promise the original session's permissions: the host applies its current
configuration. Configure that directly in the host before unattended work. A permission prompt
or denial can require your attention. Nightshift never widens access to make a commit possible.

On Codex, `--add-dir .git` holds for the session it was given to, not for a revived one. For a revived
session to commit in the `workspace-write` sandbox, name the project's git folder in
`~/.codex/config.toml`:

```toml
[sandbox_workspace_write]
writable_roots = ["/absolute/path/to/project/.git"]
```

The scope is named in `shift-log.md` on each revival. Failed revivals retry at the same scope.
`watchAgent` remains the owner-provided override for the whole command; Nightshift adds no
permission arguments to it.

`cursorFlags` overrides the Cursor permission flags recorded for revival. The first Cursor
hook reads `--model`, `--force`, and `--trust` from the CLI process that owns the session
(`--yolo` is the documented alias of `--force`). A non-empty list replaces those two permission
flags; an empty list leaves the process's own. The hook payload's `model_id` is the base model,
not the variant named by `--model`, so it is not recorded. A field that cannot be read is left
empty, and revival then uses the CLI's own default and says so. A flag added to the list after
that first hook is not passed. When `agent --list-models` returns a catalog that does not include
the recorded model, the revival leaves `--model` off, uses the host default, and parks one note.
It does not name a different model.

`archive` decides where finished shift state is filed. Filing moves a finished shift's whole folder and carries what it left open to the project. `retention` controls pruning old generated
history, after previewing the exact paths and asking. See [Archive and continue](archive.md#archive-and-continue).

| Key | Default | Values |
|---|---|---|
| `automatic` | `false` | `true` files a finished shift when it ends; a paused one stays. It never implies pruning |
| `root` | `archive` | Directory the shift folders live in, relative to `.nightshift/`. The name is yours; where it sits is not — an absolute path, a path containing `..`, or a symlink is refused when it is set, and Archive refuses one a rules file already holds. So is a folder of records in use, such as `shifts`. Writing outside the state area is an unsupported request, not a setting |
| `layout` | `name` | `name` uses the name on the contract's title line (`# Punch List — Archive follow-ups` files under `archive-follow-ups`); `date` files the first shift of a day under `YYYY-MM-DD` and each later one under `YYYY-MM-DD-shift-2`, `-shift-3` and so on; `shift` gives each shift a `shift-<id>` directory; `date-name` uses both (`YYYY-MM-DD-archive-follow-ups`). A shift with no name files by date, and a name another shift holds takes `-shift-2`, `-shift-3`. Every way, the shift's whole folder moves in, its punch list, receipts, agents and runtime files directly inside, and filing a shift again returns to the folder its id claimed |
| `templatePath` | `""` | A Markdown template for the summary Archive prints: wording and layout only, on the same terms as the handoff template |
| `historyTemplatePath` | `""` | A Markdown file saying what `/nightshift:organize-history` and `/nightshift:history-cleanup` keep and drop, relative to the workspace. It is read only from inside the project, so a path anywhere else is refused. Empty uses the plugin's [`keep-drop.md`](../plugins/nightshift/skills/nightshift/references/history/keep-drop.md). Read the rules in use, change them or go back to the built-in ones in the app's Settings, or with `ns history-rules`; the first change makes your copy, `.nightshift/settings/history-rules.md`, and sets this. Extra rules on top of them need no setting: they are in `.nightshift/settings/extra-history-rules.md`, written in Settings or with `ns history-rules save-extra`, and win where the two disagree. All of them shape the condensed history, never authorize a deletion and never drop a `Removed:` line |

A template copied from a plugin file opens with a marker line naming the file, the plugin version
and a SHA-256 digest of the plugin's copy. `ns templates` compares it with the plugin's file now and
reports each template a setting names as `current`, `changed` (the plugin's file has changed since),
`gone`, `unmarked` or `missing`, with the lines that differ. Doctor and the app's Health page say the
same, and for the history rules so does the app's Settings. None of them changes your file. When you have
compared the two, `ns templates --seen --setting <name>` renews the marker line alone, and the notice
ends until the plugin's file changes again.

`shifts` decides how the folder a shift lives in from Start until it is filed is named, under
`.nightshift/shifts/`. Start moves the plan's own folder there whole.

| Key | Default | Values |
|---|---|---|
| `layout` | `name` | The same choices as `archive.layout`: `name` uses the name on the plan's title line (`# Punch List — Export CSV` works in `shifts/export-csv/`), `date` the day, `shift` the shift id, and `date-name` both. A shift with no name works under the date, and a second one with the same name under `-shift-2` |

A team shares its project records through Git by keeping `.nightshift/` in the project's repository, or in
[a repository of its own](setup.md#share-the-records-from-a-repository-of-their-own) that has a remote. Git's
ignore rules decide what is shared: Setup copies a commented default `.nightshift/.gitignore` that
lets in the plans, decision threads, rules, receipts and filed shifts and keeps raw evidence,
private messages, STOP, leases and each shift's `runtime/` folder with the person who runs it, plus a
`.nightshift/.gitattributes` that lets Git merge plan records, findings and the pages Nightshift draws, such as
`decisions.md`, with no conflict to settle: the next drawing puts a page right. Event streams and the list of keys merge the same way. Edit both like any Git file;
Nightshift reads what Git sees. Where Git shares the punch lists or the receipts, each shift's folder ends in
a tag of its own (`shifts/export-csv-3f9a1c/`), and where it shares the filed shifts, so does each filed shift's
folder, so teammates' shifts of the same plan never meet. A started plan is shared from its shift's folder,
whose punch list names its paths from the workspace root (`./.nightshift/...`).

A shift works on the branch `start-shift --branch <name>` names: the checkout's current one, where it
works in the checkout itself, an existing work branch, or a new one made from the remote's default
branch (`origin/HEAD`, or the checkout's commit when the clone has none). Without `--branch` it gets a
branch of its own, [which the Coordinator names](shift-lifecycle.md#start-and-the-branch-it-works-on). Git refuses a
branch another worktree already holds, so two shifts on one branch go one after another. How a branch catches up with its base before a pull request is a line in the
plan's contract: a merge, or a rebase if you write so.

A member keeps their own overrides in `.nightshift/settings/<name>.json`, a rules file holding only
what they change, and selects it for one shift with `ns start-shift --plan <plan> --host <host>
--settings <name>`. That shift reads its own `shifts/<shift>/rules.json` first, then the member's file,
then the team's `rules.json`, and every agent the shift starts reads the same. Without a selection
the team's values apply. A member's file may change any setting. Credentials and anything specific
to one machine stay in that person's own environment, never in a settings file.

A plan is approved the way any change is, in Git: the proposer commits and pushes it, a teammate
reviews it and merges it or asks for changes. `ns plan-record` keeps who proposed, approved, started
and reviewed each revision; it gates nothing.

Changing `root` never moves or hides what is already filed: an older history under the previous
root stays exactly where it is, and stays readable.

Every rule above is **shift-scoped**: it applies to the bound session while `.shift-armed` exists,
one of its items is open (`- [ ] Done` in the item's file) or every box is ticked but a receipt, the diagram or blocking
evidence the gate asks for is missing, and the gate has not ended the shift. With no armed shift,
or once every box is ticked and nothing holds the shift, your session is ordinary again and none of
them are watching. They are site rules for the night, not a background scanner.

The two commit knobs read git, so they work against the repository the commit lands in — one the
command names itself (`git -C <dir>`, `cd <dir> &&`), else the tool's working directory, the
project dir, or the single repo below it. Where that is genuinely ambiguous, such as a workspace
holding two repos with the commit run from the root, they deny and say so rather than guess.

---

[Compose the work](shift-modes.md#shift-modes) · [Documentation index](README.md#documentation)
