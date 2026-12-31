# How Nightshift works

Nightshift is a native plugin for Claude Code, Codex, Cursor, and Antigravity. It adds no proxy, hosted
service, or second agent runtime. Skills define the working method, files preserve the contract, hooks enforce
the host-specific boundaries that are available, and local shell or PowerShell processes handle
scheduling and recovery when no live session can act.

The workflow skills are shared, but their host boundaries are explicit. Each resolves the
host-opened project through Claude Code's project path, Cursor's project path, or, on Codex, a
Nightshift recovery override or the launch directory captured before any shell call can change it.
Those become one neutral task-root and workspace name. Bundled files follow the same pattern:
Claude Code substitutes its plugin root, Cursor uses `CURSOR_PLUGIN_ROOT` when set, and Codex uses
its plugin root when available or the absolute path attached to the loaded skill. From there the
skill uses one neutral plugin-root name. Hooks, session signals, permissions, and watchmen remain
separate where the hosts actually differ.

## The work contract

Setup creates a local `.nightshift/` workspace. Each shift keeps one folder in it,
`shifts/<shift>/`, [from planning to the archive](shift-lifecycle.md#one-folder). Its important files are plain
Markdown:

- `README.md` — the home page, which links the contract and every item in order, with its state and its receipt; a closed item shows **already done** or **not needed**, and one that became a draft shows **moved to drafts**;
- `contract.md`, `gates.md` and `items/` — the punch list: your rules for the work, the checks it must pass, and one file for each item with its box;
- `receipts/` — live item progress, results, verification, and measured token usage and duration;
- `inbox/decisions/` — one file per decision made without blocking the shift, saying whether the person decided or the agent did; `inbox/parking-lot.md` is the table of them, and `.nightshift/decisions.md` lists every decision of the project;
- `inbox/snags/` — one file per finding; `inbox/snag-log.md` is the table of them;
- `shift-log.md`, in `runtime/` — progress, stalls, recovery, clock-out, and each change of the
  punch list: what changed, when, and who made it, also while the shift is paused. The timeline
  shows those changes, and an item that left the list stays there with where it went.

Beside the shifts, the project keeps what they share:

- `plans/` — one folder per plan that waits for Start;
- `inbox/` — the decisions and findings that filed shifts left open, each a file under `inbox/decisions/` or `inbox/snags/`;
- `staging/drafts/` — one file per draft or idea: known work for a later shift, with
  `staging/drafting-table.md` as the table of them;
- `staging/work-orders.md` — catalog work composed by Hunt or Quality, created the first time Hunt
  stages an order;
- `product/product-research.md` and `product/opportunity-map.md` — evidence and continuation state
  for product evolution, created the first time a product-evolution item is cut.

Everything else the runtime keeps — markers, locks, the lease and session, the policy snapshot, usage
accounting and the evidence ledger — sits in the shift's `runtime/` folder, and what belongs to no shift,
such as the work target, in `.nightshift/runtime/`. You rarely need to open any of it. The
[state map](../plugins/nightshift/skills/nightshift/references/shift/state-map.md) names every
file and who writes it.

### What goes where, and how records link

A shift leaves three kinds of things for you, and you turn them into work:

- **A decision** is a question only you can answer. The shift chose a default and went on. You keep the
  default, change it, put it into a plan as a follow-up, or put it off.
  One you make in a conversation is recorded there too, with your reason and what
  you turned down.
- **A finding** is something an agent saw. On a shift a bug is fixed on the spot and the finding says how,
  unless you turned that off for bugs outside the shift's own work (`shift.fixBugs`). In any other
  conversation, a bug the agent leaves unfixed is written with the project's findings. One left open waits
  for you: close it, or keep it as a draft.
- **A draft** is known work for a later shift, yours to write or to ask for. An **idea** is a draft that
  is not worked out yet. Pick some, and they become the items of a plan.

Each can carry a **priority** and **tags**. Both are catalogs, so you can rename, recolour, reorder, hide
or add to them for yourself or for the team. Critical, High, Medium and Low ship, each with the words for
when to use it, and lists show the most urgent first.

Records link both ways. Put a decision off, and the decision names the draft and the draft names the
decision. Put the draft into a plan, and the item names the draft and the draft names the plan. From any
of them you can follow the work back to the question it came from.

**Decisions made in a conversation.** In a project that uses Nightshift, Claude Code, Codex and Cursor are told
as a conversation starts how to record what you decide with `ns decide record`, and to write work you put
off as a draft. They are told once, and again after the conversation was compacted. The agent judges
what is worth keeping, records only what you decided, and says in one line that it did. The record says
the person decided, that the agent wrote it down for them, and which conversation it came from. When
you ask the agent to choose, it records with `--asked-to-choose` and the record says the agent decided.
It goes to the decisions of the shift the conversation works, and an agent that
takes that shift over is told to read them. With no shift it goes to the project's own `inbox/decisions/`. `conversations.recordDecisions` set to `false`
turns it off, in the app under the project's settings or in `rules.json`. Your `AGENTS.md` and `CLAUDE.md`
are not touched.

**An older drafting table.** Drafts used to be lines of one page, `staging/drafting-table.md`. The page is
now built from one file per draft. The first `ns draft` command, `ns pages` or a look in the app moves each
box and bullet below the line into its own file, and the page lists it from there: nothing is rewritten by hand and nothing is lost.
A `## Plan` heading and any other text on the page stay as you wrote them. When a team shares the folder
through Git, everyone needs this version of Nightshift to see the drafts in full. An older version shows
the table, and a line typed there with one becomes a draft the next time a newer version reads it.

Completion lives in checkboxes, not in a conversational claim. Normal clock-out is reached only
when the box of every item in `items/` is ticked; checkboxes anywhere else do not belong
to the gate. A crash or compaction can discard conversation detail without discarding the
objective, completed items, open work, or verification still due. Product-evolution and
owner-walkthrough shifts also keep the active unit's completed work, decisions, rejected paths,
exact next action, and remaining verification in `opportunity-map.md`.

**The agent keeps your contract and gates in mind.** Nightshift gives the agent both as text when its work begins,
and again after its conversation was compacted or another session takes over. Each helper gets them too.
Change one while the shift runs, and the agent is told what changed and what it says now with its next
step.

Only the items of the shift's own folder belong to the active contract. A list alone does
not activate hooks: Start, or a Hunt or Quality path that starts immediately, creates
`.shift-armed` after preflight. The clock-out gate and owner rules are active while that marker
exists and the shift has not ended. A `STOP` order keeps hardhat on until clock-out writes
`.nightshift/shifts/<shift>/runtime/.ended`; when no conversation is at work on the shift, Stop clocks it
out at once. Open boxes stay as the record. Reset is the manual escape.

**A finished shift stays finished.** Adding an unchecked item afterwards does not put you back on
shift: the gate releases, your rules stop applying, and the watchman will not revive it — the
punch list is an ordinary to-do file again, whatever leftover marker is still lying about. Working
those items takes an explicit Start, which arms a new marker. A list is not a shift until someone
starts one.

**A paused shift stays whole.** One that stopped with items left, whatever stopped it, keeps its folder,
contract and receipts, and Start [goes on with it in place](shift-lifecycle.md#pause-and-resume). An open
item can be marked already done by the owner, and that mark taken back, until the shift is archived. Archive moves
a finished shift's whole folder, contract included, and a new plan starts from the contract its profile picks.

When a shift has open items, Start asks nothing but, in a big conversation, whether to work them in a fresh
session; otherwise it offers the plans and drafts that wait.
Before it arms, it runs one native preflight —
`ns start-preflight` (native Windows: `ns.ps1 start-preflight`) — which prints
one verdict per line: `ok` for a fact worth stating, `warn` for something the owner should hear
while the shift still arms, and `refuse` for a condition that stops it. The sentences are
byte-identical on POSIX and native Windows, so a scheduled or headless start behaves exactly like an
interactive one. Host-specific detail behind a verdict lives in
[`references/hosts/`](../plugins/nightshift/skills/nightshift/references/hosts/).

Immediately after arming, Start — and Hunt or Quality when they start immediately — make a
harmless host-shell probe—Bash on POSIX, PowerShell on
native Windows—that records `.shift-session` before item work and creates `.shift-lease` for that
process. Only that probe makes the first claim: until it runs no conversation is on shift, so a
tool call or stop attempt from any other conversation leaves the armed site unbound. A stop-work
order drops the record and keeps the lease, and only the conversation the lease names records
itself again. The complete session record appears atomically; if two Start probes race,
one wins and the other is explicitly rejected. Gate and guard decisions then apply to the bound
session and current lease owner; another conversation opened beside the shift can chat, ask, or
issue the stop-work order without inheriting the shift gate. The session record's fifth line names
its host (`claude` or `codex`); legacy records without that line belong to Claude Code.

Start also refuses to place a second agent beside a live shift. It returns the recorded session
handoff instead. Another conversation remains outside the gate, but it is not
permission to start another shift on the same contract. It is outside the shift command guards too,
whatever state the shift or its records are in: no call of it is refused and no end of its turn is held.
It can chat and ask freely, but it is not a safe channel for commands the shift rules deny. Two commands
alone, `ns extend` and `ns set-rule`, run there only when you asked for the change.

`rules.json` contains the owner-controlled hooks configuration. `runtime/work-target` records what
receives code changes when state lives in a parent workspace. `state-version` names the layout, now `5`. A
project on an earlier one is refused by Start until `ns migrate-state` [moves](migrate.md#migrate-an-existing-project)
it, preview first. Changes that wait within the current layout never hold a shift: Start names the command and goes
on. Newer or malformed state fails closed rather than being read by older hooks.

## Three policy layers and one resolved view

Nightshift separates **what the project always forbids**, **what the owner usually prefers**, and
**what tonight's shift authorizes**:

| File | Role |
| --- | --- |
| `rules.json` | Permanent boundaries: tool denies, commit guards, retention, and the five elevation categories (`sudo`, containers, global-packages, daemons, external-services). The shipped template allows each; set any to `deny`. Containers cover the Docker socket and create-state verbs (`run`, `create`, `compose up`, `start`, `build`); read-only forms such as `docker ps` and `brew list` are not gated. Hardhat is hardening, not a sandbox. |
| `shift-defaults.json` | Only in a workspace that has not migrated. The same four remembered choices now live in the `shift` block of `rules.json`; `ns shift-policy migrate` moves them, and until it runs they are still read from here. Neither file is ever the source of an effective value. |
| `shift-policy.json` | Tonight's authoritative snapshot: deadline, verification level, tooling policy, one-shift elevation allowances with provenance, and the shift identity they bind to. Written by composition or Start; guarded while armed. |
| `settings-in-force.json` | Every setting in force when the shift started, with where each came from. A later project or profile change does not replace it, except a new ban. |

Status and Doctor render **one resolved policy block**: every effective setting, its source file,
and each elevation category with whether it is allowed permanently, for one shift, or denied.
Preflight compares punch-list needs against that view before arming.

**Verification profiles** (`fast`, `balanced`, `strict`, `custom`) decide when the punch list's
gates run: `fast` never (items and receipts only), `balanced` once before clock-out, `strict`
before every tick and once at the end, and `custom` on the cadence the punch list names. Owner
rules remain authoritative.

**Profiles.** A profile is an entry of the profiles catalog. Every section is optional: for the
plan, a plan item, a plan contract, the checks, skills, and the plan room's brainstorming, evidence
and review; for the shift, a receipt, a morning report, when the checks run, what is kept from the
agent, and permissions. A section it leaves out stays as the project has it. A plan keeps a copy of
the profile it was made from; changing or deleting that catalog entry later leaves the plan, its
shift and the archive as they were. A change reaches new plans, and others only when the owner
applies it: Review shows what would change in each, and the owner ticks where to apply it. What
was changed by hand stays. A shift that has ended is never changed. A plan's profile answers first, then the project's profile, then the project's own
rules. A plan's or a shift's own setting answers over every profile. What a profile holds answers
before the project's own setting. What it leaves out is the project's. What the project forbids
is added to, never taken away. When a shift starts, those settings are copied into it. A later
change of the profile or the project reaches that shift only when the owner applies it, except a
new ban. When a waiting plan has no profile, the app's Start asks whether
to choose one; **No profile** lays no profile over the shift, and what the owner set on this plan
itself stays in force. A plan that has a profile starts
without that question. A start nobody watches, scheduled or from the command line, never waits
for the question and goes on with no profile of the plan's own. The shipped profiles are
Recommended, No checks, Checks at the end, Checks on every item, No push, Own branch only, and No
secrets in commits.

**Tooling policies** are `existing-tools` (scan with what is already installed),
`review-missing` (hold the clock until the owner approves a plan for what is missing), and
`auto-add` (add tools under the elevation categories the shift already allows), the default.
Artifact mode is always `existing-tools`. Start never asks: a composition step records the choice on the policy
snapshot, and Start works with what it finds.

**Parsers.** The core reads `rules.json`, `shift-policy.json` and every hook payload itself, so no
platform needs `jq`, Python or another parser. An unreadable or unsupported rules file fails
closed and does not arm. An MCP payload the hardhat cannot decode is treated as if it addressed the
process lease, so an opaque call is denied rather than waved through.

## Mechanical gates and owner rules

On Claude Code, Codex, Cursor, and Antigravity, an attempted stop with open punch-list items receives the
focused contract again. On every host, hook-backed rules can deny commands, protected paths,
suspicious secret patterns, or commits under the wrong identity.

The five elevation categories are allowed by default; the owner sets any of them to `deny`. Optional command, path, identity, and secret
guards (`forbiddenCommands`, `protectedDirs`, `expectedEmail`, `neverCommitPatterns`) stay empty
until the owner sets them; Setup proposes them and the owner chooses. The three explicit
question-tool entries are the exception: the shipped rules park questions so an unattended shift
does not wait, and the owner may set any of them to an empty string to allow that host's
question tool. Active rules hold in every permission mode, including a
broadly permitted unattended session. That combination lets the host run without approval prompts
while hooks still enforce the owner's configured boundaries—a frictionless permission mode plus
an owner-specific denylist that host permissions alone do not express.

Hooks enforce the command and stop boundaries; each item's checks verify the work, and you review
the commits.
Doctor (`/nightshift:doctor`) prints what
Nightshift resolved — facts, warnings, and classified next actions — and never repairs.

## Questions, stalls, and deadlines

During a shift, questions are parked with a sensible default instead of silently waiting for the
owner. The record says the agent decided with nobody asked, and that the person has not confirmed
it, and names the agent by its program and model, with its character when the plan gives it one.
An owner watching live can answer immediately; otherwise the decision remains on disk for
morning review. Approving that default keeps the agent as who decided and names who confirmed it.

That mechanical policy is explicit in `rules.json`: `toolDeny.AskUserQuestion` controls Claude
Code, `toolDeny.request_user_input` controls Codex, `toolDeny.AskQuestion` controls Cursor, and
`toolDeny.ask_question` controls Antigravity. A non-empty value denies that exact tool with the owner's
message; an empty value allows it. Cursor runs no hook for its Questions card, so nothing enforces
its entry there: Start says so, and the agent parks instead of opening it. The
[tool-rules reference](knobs.md#tool-rules) explains the remaining contract text an owner changes
for an interactive, ask-and-wait shift. When a workspace's rules file lacks one of these entries,
Setup offers to add it.

With `askOwner` on, a significant owner decision is still parked with its default, and the shift
also pings the owner's phone and keeps working. A reply in the host's app becomes the decision;
after `waitMinutes` without one the default stands and the entry says the shift tried. See
[Ask the owner by phone](knobs.md#ask-the-owner-by-phone). With `askOwner.mode` set to `ask`, each
parked decision also opens a card in the app with the time left to answer; see
[Ask the owner live in the app](knobs.md#ask-the-owner-live-in-the-app).

Run directly authorizes reasonable, reversible implementation defaults without a second approval
pause. Significant decisions, rejected paths, and rollback instructions stay in decision files
for morning review; publishing, destructive changes, and owner policy remain out of scope unless
explicitly authorized.

Review-first Hunt and Quality shifts scan or draft only and arm nothing until the owner approves.
Copyable owner requests for each combination are in [Shift modes](shift-modes.md#shift-modes).
Run-direct paths perform the same Start preflight before arming.

A no-progress stop attempt is logged as a stall while the finite contract remains open. Owners who
prefer a hard retry cap can set `NIGHTSHIFT_STALL_MAX=N`. Open-ended shifts require a deadline
in `.nightshift/shifts/<shift>/runtime/deadline` as UNIX epoch seconds; Start refuses to arm one without it. Finite
shifts may also use one as a cap.

The stall guard counts ticks, evidence checkpoints, new commits on the shift's branch or on one of its
agents' branches, and what agents write in receipts and the logs;
[Owner knobs](knobs.md#tool-rules) lists exactly what counts. A deadline bounds the whole shift, and an
[item budget](item-budgets.md#item-budgets) bounds a single item. Without either, or a stall cap, a
finite shift that keeps failing stays held for you. You can ask for
[more time or another rule](shift-lifecycle.md#give-a-running-shift-more-time) while the shift is armed.

## The plan room

What you can do in the room, from stress-testing the plan to sizing it from past receipts, is in
[The plan room](plan-room.md#the-plan-room). This section covers how the room holds.

Planning is a conversation that must not drift into building. The plan room holds that line with the
hooks rather than with a prompt, so it holds however the request is worded and however long the
conversation runs.

**State.** `/nightshift:plan` runs `ns plan-enter`, which writes `.nightshift/runtime/plan-room`. The
command's answer names this opening, and the hook that runs after the command binds the room to the
conversation that ran it, however the host wrapped the command. A subagent's call binds nothing. Each
planning conversation has a room of its own, three lines in that file, and is fenced by it alone; every
other conversation in the project works normally. The conversation working an armed shift cannot enter:
the command is refused and says why, because a fenced shift could neither work nor clock out.

**Reminder and limits.** While the room binds a conversation, each message you send carries a
planning reminder on Claude Code and Codex. The edit tools write only the plan's own folder and the
drafts, and the decision files and snag files for review answers. The tools and commands on your `planRoom` lists in `rules.json` are blocked, by
default `git commit`, `git push` and `git tag`; reading, search, the web, questions and every other
tool run. A denial tells the agent to tell you that the plan room is open, that nothing was changed,
and how to leave. The planning conversation may not touch the marker, run `plan-exit` or start a shift.

**Leaving is yours.** A room is closed only by something you typed in its conversation. On Claude Code that is the
`UserPromptExpansion` hook, which fires only for a command you type, on `/nightshift:plan-exit` or
`/nightshift:start`. On Codex it is the `UserPromptSubmit` hook, on a message that starts with
one of those commands. On Cursor it is `beforeSubmitPrompt`, on the same
commands. On Antigravity it is `PreInvocation`, on the last message you typed. A skill the agent invokes reaches none of these. `ns plan-exit` in a terminal works
everywhere, closes every open room of the project, and is the exit wherever a host's prompt hook does
not run. `/nightshift:start` closes the room before Start's preflight runs. A room open in one
conversation never holds back a shift that another conversation, the app or a terminal starts. The
[host references](../plugins/nightshift/skills/nightshift/references/hosts/) record what each host's
prompt payload carries.

**The discussion.** `.nightshift/plans/<name>/discussion.md` is the plan's notebook, holding where the
discussion stands, the decisions, the options rejected with the reason, and the
open questions. The agent writes it as the discussion moves, without asking. `plan-enter` lists every
open plan, so a new conversation, a compaction or a new day resumes where the last one stopped. A
topic closes as `captured` (it is in the punch list, on your yes) or `dropped`. The notebook stays in the
plan's folder, so it goes with the shift into the archive.

**Morning review.** `plan-enter` also lists what the last shift left for you: the morning receipt,
the receipts index, every parked decision and snag still open, and every item still open or stopped
once no shift is running. The agent walks you through them one at a time and writes each answer where
it belongs. A parked decision gets `answered`, a snag gets its disposition, and new or reworked work
is drafted for the next shift. The punch list stays yours to edit. After Archive, the review reads
what the filed shift left to the project.

## Recovery

No hook can recover the session it was running inside after that process dies. Nightshift's
watchman runs outside the session, records the active conversation identity, and wakes
periodically. The default cadence is ten minutes and is owner-configurable.

Each host has its own watchman. It acts only on a shift recorded for its host and requires positive
evidence before reviving a dead session. When a resumable identity exists, they target that conversation first;
the host-specific continuation and fresh-session fallbacks below cover failed resume attempts or a
missing identity. They never revive merely because a workspace “looks stuck”: builds, syncs, logs,
and all other project-file activity do not vote on session life. They stand down for a completed
shift, a stop-work order, quitting time, or a shift owned by another host.

Immediately before each revival attempt, the watchman atomically advances `.shift-lease` to a new
generation and passes that generation's ownership nonce to the child process. Every observable
tool call from the bound shift is checked against the lease. The recovered child is admitted; an
older UI or headless process on the same conversation is denied and told to reopen the thread. A
retry advances the generation again, fencing a previous recovery attempt that outlived its caller.
The clock-out gate checks the same ownership before changing stall, STOP, ending, or receipt state.

The lease is scoped to the shift, not the project. Unrelated tabs and conversations continue to
work normally, while a second Start still refuses because an armed shift already exists. Normal
completion, a processed stop-work order, quitting time, or an opted-in stall ending releases the
lease. It is transient, excluded from receipts, and its capability is omitted from support output.
While the shift is active, hooks deny its own conversation and agents any call that targets the lease;
ownership changes only through Start, the watchman, or clock-out.

One narrow fail-closed window exists when recovery began before any session identity could be
recorded. Until the recovered child's first observed call binds its new identity, Nightshift cannot
distinguish that child from another conversation, so only the child carrying the recovery nonce is
admitted. Once bound, unrelated conversations are free again.

Native Windows runs the same core with the same lease and marker contract. It identifies the host
ancestor through the system's own process list, verifies a recorded PID with its creation time, and
gives the lease and session records an access list of their own. Task Scheduler generation is the
Windows counterpart to launchd, cron, and systemd generation. The complete parity and the conservative
limits around process evidence, login state, and filesystems are documented in
[Native Windows](windows.md#native-windows).

Claude Code provides additional transcript and session signals. Its liveness ladder checks the
shift transcript for the owner's Escape first, then checks current transcript activity (the
session's own transcript or a subagent of the session still at work), the recorded process, the host's `claude agents --json` roster, and other Claude processes in the
project. Any positive evidence of live work—or unavailable process evidence—stands down rather
than guessing. A live session whose latest conversation event is an API error can instead be
classified as wedged and resumed. A clean `SessionEnd` also stands the watchman down.

A session that waits on its agents is working, not stopping. While they work and nothing else can start,
the clock-out gate lets the session's turn end with the shift armed. Claude Code wakes the session when its
own subagent reports, and `ns wait-agents` or the watchman does when an agent with a process of its own ends.
A subagent silent for the idle window (`idleWindowMinutes`) no
longer counts, so a hung one falls back to the usual hold and revival.

Positive revival evidence is the inverse: a recorded process proved dead, a responsive host roster
without the shift session, or an API-error event at the end of a live conversation with nobody
acting.

Codex SessionEnd stands the watchman down: closing, archiving, or an idle unload (about 30
minutes with no client) is pause-recovery. The punch list stays; Start re-arms. A crash that
never fires SessionEnd still revives. Codex cannot be started from inside its own sandbox, where Start
launches the watchman, so the next hook, which Codex runs outside the sandbox, starts a watchman there
in its place. A fresh `.shift-pulse` or a growing rollout keeps
the watchman standing by. A live process that stays quiet for `idleWindowMinutes` (30 when
that knob is absent) — stale pulse, unchanged transcript, under a second of CPU across its
process tree, and no build, test, or browser child — is stopped and revived like a dead one.
Empty pid alone is not death.

A Codex turn that ends on an API error closes with `task_complete` carrying an `error` object and
leaves the session open and quiet. Until the rollout moves again, the watchman treats that
signature as a wedge whatever the process evidence says, records the gap once from the moment the
turn failed, and resumes the conversation. A usage limit (`usage_limit_exceeded`) waits for the
reset time Codex reported, then resumes. With `watchAfterUsageLimit` set to `false`, the watchman
records the limit and stands by for the owner instead, unless a later coordinator host is recorded
and the reset is further away than the wait, in which case the coordinator moves as
[Moving the coordinator](#moving-the-coordinator) describes. The knob itself is in
[Owner knobs](knobs.md#owner-knobs).

A Claude Code session that reaches a usage limit gets Claude Code's own note to wrap up. At the next
stop the clock-out gate releases the session instead of blocking it, with the shift still armed and
its boxes open, and logs the release. The conversation's turn has ended and its process stays alive,
so the watchman reads that tail (the limit note, or Claude Code ending the turn over a Stop hook that
kept blocking, with no prompt since) as a session nobody will continue, and revives it the way it
revives an API-error wedge. A revival that meets the limit again fails and is retried at a later
wake; one that works makes the transcript move, and the next wake stands by. A session the owner,
or Claude Code's own automatic continue, has already picked up again is left alone.

On every host, a usage limit whose reset is more than `watchLimitMaxWaitHours` ahead (shipped 5) is
not waited out. The watchman records the limit, logs the reset time once and stands by for the
owner, and it does not revive that limit even as the reset comes closer. A session that moves again
ends the hold. `0` waits for any reset.

With the shipped rules, each Claude watchman wake makes up to three attempts when it has a session
ID: `claude --resume <id>`, then `claude --continue`, then a fresh `claude -p`. Without a recorded
ID, the first attempt is `--continue`. Codex also makes up to three timed attempts. The first brings
your own chat back: it is woken where it is open in Codex, and resumed with `codex exec resume` when it
is closed or stays silent. The others are fresh `codex exec` sessions. A chat counts as woken only when
it works on the shift, and a message that starts nothing is taken back. The pauses come from
`watchRetrySeconds` in `rules.json`.

Codex begins no turn when a command left running in the background ends, so a Coordinator there does not
hear that an agent ended. The watchman, which looks every 15 seconds, wakes its open chat then.

Every attempt re-runs the host's liveness ladder first, so an owner action or returning session
cancels the remaining retries. An exhausted wake waits for the next one rather than declaring the
night over.

### Moving the coordinator

Those resume attempts stay on the host that owns the shift. `agents.coordinator.fallback` is a
separate list: later destinations the watchman may start when this one cannot continue. Each
entry records its own `host`, `connection`, `model` and `effort`, each kept apart, and one left
out is that host's own default. An entry with no host, or a host other than `claude`, `codex`,
`cursor` or `antigravity`, is skipped. The list is walked forward, and the entry in use is
remembered by its place, across restarts of the watchman, so two entries on one host (two
provider connections, say) are two destinations. While your own selection runs, the next start
is the first entry; an entry that only repeats your host, naming no connection and no model, is
that selection and is passed over. When nothing follows the entry in use, revival stays where it
is.

A move starts a fresh session in the shift's own worktree. It is given your fresh revival prompt
and a short handoff made from the shift's records: the shift, the folder to work in, the punch list,
the item in hand and its receipt, the rules, your messages and the parked decisions. Nothing of
the earlier conversation goes with it: no session id, no transcript, no summary. The handoff is
the same few lines however long that conversation was. If the records leave one question open,
`ns recall --find "<words>"` returns a short excerpt of the shift's own earlier session, where the
computer that ran it still keeps it; a shift never needs it to carry on.

The watchman consults the list before it stands by or resumes, for a usage limit, an idle session
whose turn ended on a limit, a wedge, or a revival the host did not accept. A network error — no
connection, DNS, or the API cannot be reached — never starts the next host: another model cannot
clear it, the shift stays on the same agent, and the watchman keeps trying until the connection
is back. An answer the API did give, such as 500, overloaded or authentication, is not a network
error. Three cases start the next host:

- The host reports an error that trying again cannot fix: a lost sign-in, no credit, an endpoint
  that is gone. This moves at once.
- Launches keep failing at once: the CLI reports an error, at most one turn, no tokens, and ended
  within seconds, `agents.fallbackAfter` times in a row (shipped 2). A figure the CLI does not
  report is unknown and never counts as nothing done, and a launch that did work starts the count
  again. A network failure is left out of that count and does not reset it. `1` moves on the
  first; `0` turns moving for failed launches off, terminal errors included. The destination
  left is not tried again for `agents.cooldownMinutes` (shipped 30), and the shift log, one
  notice and Doctor say so with the time.
- The host's record names a reset further away than `agents.coordinator.waitMinutes`. The
  shipped value is 20. A missing value means 20. `0` moves as soon as the limit is seen. A reset
  inside the wait stays here when the watchman was going to wait it out. A session it was about
  to revive stands by for this wake instead, because the limit will clear inside the wait.
- The record names no reset. The watchman waits the same number of minutes, standing by and not
  resuming, then moves.
- A revival attempt fails for a reason other than meeting the same usage limit again or a
  network error, `agents.fallbackAfter` times in a row. Each failure before that stays on this
  host. A revival that meets the limit again is retried after the reset, as the Claude Code and
  Codex paragraphs above describe. A revival that fails on the network is left out of the count.

The next host is a fresh session on the punch list (`freshRevivalPrompt`), carrying that entry's
model and effort when they are set. The watchman takes the lease, records the shift as that host,
parks one notice and writes one shift-log line. The line names both hosts, the model and effort
when the entry has them, why it moved, and the reset it saw (`none` when the record had no
reset). It then starts that host's watchman and exits. A later limit on the new host uses the
entry after that one. A start that cannot run the next CLI is logged, and that wake stays on the
current host. An empty fallback leaves the watchman on the host it has.

The wait and the list are read live: the shift's own rules file, then a member settings file
selected for the shift, then the team's `rules.json`. [Owner knobs](knobs.md#agents) lists the
fields. A Builder's fallback is a different list. The Coordinator starts that next Builder itself;
the [agents reference](../plugins/nightshift/skills/nightshift/references/shift/agents.md#one-shift-three-roles)
is the order and one filled example.

Codex same-conversation revival uses `codex exec resume` only for a resumable identity in
`.shift-session`. A missing identity, and a recorded one that cannot be resumed (a ChatGPT thread
handle, a rollout path, or any other non-resumable shape), starts a fresh session. The punch list
is the handover, and the shift log says the session is new. A conversation that is still live is
not joined by that fresh session. When the shift goes on in another session than your own chat, the shift
log and a notice name it, with why, in Codex's own words, and the command that opens it.

### Reopening a revived thread

A headless revival appends to the recorded Claude conversation, but an IDE panel that was already
open does not reload turns written by that external process. Close and reopen the recorded thread
from conversation history to see the current transcript. When a recorded session ID exists, the
watchman writes `claude --resume <session-id>` plus Cursor and VS Code deep links to
`shift-log.md` after the headless subprocess exits successfully—which may not be until that session
finishes. The recovered session needs no owner monitoring: it continues against the punch list. For
optional inspection, `shift-log.md` says when an outage started and how it ended, and
`runtime/watchman.log` has each try.

A revival that takes ends that outage. When the session is brought back and then dies again for
the same cause, with no item finished in between, `recovery.tellAfterDeaths` times (shipped 3),
the person is told once: a notice on the shift's page, and `notifyCommand` when one is set. The
notice names the shift, the cause and the open item. The watchman keeps trying. A finished item
or another cause starts the count again. `0` turns telling off. A usage limit and a signed-out
CLI are waits, not deaths. A network failure of a session that was brought back counts as a death
of that cause. The project, a plan and a shift may each set the figure.

The shift log stays on the computer that ran the shift. A record that Git shares, such as a notice or the
morning report, says `ns conversation <label>` in place of the command and the links. Run that on the
computer that ran the shift to get them, or press **How to open the conversation** on a notice in the app.

Writing in the unchanged panel takes the shift back: the message hands the shift to that conversation,
the background session ends, and the agent starts by saying so and reading what that session left. The
shift's page in the app says while a background session is at work, and since when. The panel still shows
the old transcript until it is reopened, because the hand-over cannot refresh the host's UI. A shift that
went on in a new session is not handed over this way: the agent in the first chat says which session has
it, and works on none of it. Stop the shift, then start it in that chat, to bring it back. Claude live refresh is tracked in
[anthropics/claude-code#82655](https://github.com/anthropics/claude-code/issues/82655).

Codex has the same stale-window boundary: `codex exec resume` can append to the durable session
without refreshing an already-open Desktop thread. Reopen it before prompting again. The lease
fences observable tools in the stale process; it does not repair the display. Upstream tracking:
[openai/codex#28259](https://github.com/openai/codex/issues/28259) and
[openai/codex#21743](https://github.com/openai/codex/issues/21743).

## Stop means stop

Escape and Ctrl+C remain available host interrupts; Nightshift cannot override the owner's
keyboard. They pause or interrupt the current process without clearing the punch list. A clean
Claude session exit is different: it tells the watchman to stand down until Start re-arms. A
headless session has no Escape. On Claude Code, Escape in the shift transcript also tells the watchman
to stand by. On Codex, closing the session fires SessionEnd, which pauses recovery until Start
re-arms. To stop the shift itself on any host, use `/nightshift:stop` or the terminal command in the
folder you opened:

```bash
ns stop-shift
```

Native Windows PowerShell:

```powershell
ns.ps1 stop-shift --project C:\absolute\task\root
```

Add `--shift <name>` when several shifts are present. The command writes the shift's `STOP` marker,
stands the watchman down, tells the agents, and returns after that. `--now` and an unattended clock-out
still finish in the same call. The item's time and tokens settle afterwards, however large the conversation. Each agent finishes the command it runs, the guard refuses anything new but
the wrap-up, and then the agent ends. With `--now`, the agents Nightshift started end at once. A watchman that the host's sandbox
hides from the command obeys the marker itself within 15 seconds. The gate honors the order at
the next stop attempt and writes the shift's `.ended` marker. The deadline and punch list stay.
Reset (`ns reset-shift`) drops runtime markers and the deadline. Purge
deletes that project's `.nightshift/` after an exact `--confirm-path`. None of them uninstall the
plugin.

[Terminal controls](commands.md#terminal-controls) covers the manual marker.

Open boxes remain open, preserving the exact stopping point, and Start
[resumes the shift in place](shift-lifecycle.md#pause-and-resume).

## Receipts

Nightshift leaves receipts, timestamps, cycle logs, parked decisions, and snag dispositions under
`.nightshift/`; work-target commits live in the project's own Git history. As shipped, the state folder is
ignored by the project repository. Setup can
optionally version it in a separate local-only Git repository, a private backup that is off by default:
Nightshift gives it no remote and never pushes it. Clock-out and Archive commit it with `git -C`,
identity `nightshift@localhost`, and `commit.gpgsign=false` so a global signing requirement cannot
stall a headless snapshot.

A team can share the records instead, from either of two places: the project's repository, or a repository
of the records' own inside `.nightshift/`. The second is shared once it has a remote, which you add and push
to yourself. Both behave the same: a start names the rules and plans a pull changed and goes on, a shift a
teammate started [goes on in any clone](shift-lifecycle.md#go-on-with-a-teammates-shift), each shift's folder
ends in a code of its own, Doctor names tracked files that should stay private, and `ns share` works in the
repository that holds the records. It lists the pages Nightshift draws and the person's own files the team
gets, except evidence, keep, characters, the provision baseline, the receipts repository, and an image or JSON file in an item's receipt folder; what is not listed as shared stays with the person. When a kind of
record becomes private, Git still holds what it already committed; taking those files out of Git is
a conversation with the agent, which finds from the remote whether they were pushed, never
rewrites a commit that was, and takes a file that is only staged out of the index.

A shared record names nobody's computer. A path in the workspace is written from the workspace root, any
other path in the home folder from `~`, and a conversation as `ns conversation <label>`; its real id stays in
`.nightshift/runtime/conversations`, which Git does not share. While a shift whose records are shared runs,
the same step, at each ticked item and at its end, replaces a password, key or token with `…`. The shift log
says in which file it did so and of what kind, never the value. While `takeOutSecrets` is true, a pattern of the owner's that cannot be
read is named, and Nightshift's own list still runs. Nightshift looks for common passwords and
keys and can miss some, and it can also take out harmless text that looks like one. Checking what goes in
before a push stays the person's job. A secret already pushed must be changed: taking it out of the file
does not take it out of Git's history. Records written before sharing began stay as they are until you say
so: `ns share` and the project's **Settings → What your team gets** in the app list the ones that hold a
home path or an id, and, while `takeOutSecrets` is true, the ones whose text seems to hold a password, key or token, with the kind and the
line and never the value, and clean the ones you name. Settings, files with signed lines and a shift's raw
data are listed and not written again. Totals of time and tokens count a label and its id as one conversation.

The gate blocks every turn that ends with work still open, and the reason it returns is the owner's `clockOutMessage`. With `clockOutReminderMode` set to `changed-only` it sends that message when something actually moved and one short line when nothing did — and anything it cannot be sure about, including a compacted conversation, counts as moved. The block never becomes optional and its reason is never empty.

Archiving moves a finished shift's whole folder to `.nightshift/archive/<name>/`, and what it left open goes
to the project.

For the review workflow, see [Receipts and token usage](receipts.md#receipts-and-token-usage) and
[Archive and continue](archive.md#archive-and-continue).

## Different strengths on each host

Claude Code, Codex, Cursor, and Antigravity each expose the stop event the clock-out gate uses to
refuse an early clock-out while items remain open. All four get the persistent contract, owner rules, bounded
shifts, recovery after a dead session, isolated changes, and reviewable progress, from one package
of native skills and hook wiring; Nightshift wraps and proxies nothing.

Cursor is a third native front door (`.cursor-plugin`, shared skills, Cursor-shaped hooks). It
shares the same `.nightshift/` site. Clock-out reads Cursor's `stop.status` (`completed` | `aborted` | `error`). A live
Stop-button payload sends `aborted` — same owner interrupt as Claude Escape: the gate
releases, the punch list stays, the shift stays armed. Agent completion with open boxes
keeps the gate; `error` is not owner-stop.
`sessionEnd` reasons `aborted` and `user_close` record a clean-close marker for the Cursor
watchman. The bound conversation is the origin IDE tab (`conversation_id` under
`~/.cursor/projects/.../agent-transcripts`). Cursor's CLI (`agent --resume`) uses a separate
store (`~/.cursor/chats`). Those ids are not interchangeable: never pass the IDE
`conversation_id` to `agent --resume` and call it the same chat. Start arms the Cursor
watchman when `watchMinutes` is not `0`. After an IDE death it mints a CLI session
(`.shift-worker`) and resumes that id; later wakes resume the same session. The origin IDE
tab is denied with the attach command while that session holds the shift. Other IDE tabs in
the same project stay outside the gate. Closing the origin tab is not a clean session end
once a session is recorded. Do not arm the Claude or Codex watchman from a Cursor session.
Add the public GitHub repo as a Cursor marketplace source
(`.cursor-plugin/marketplace.json` at the repo root, same role as the Claude
marketplace file). The Cursor CLI (`agent`) runs the hooks shipped with an installed plugin. Its
print mode (`agent -p`) runs the tool and session-end hooks, and neither the stop hook nor the
prompt hook: the guards, the pulse and the receipts' notices work there, and nothing holds a turn
that ends with open boxes. A shift with every box ticked and no record the clock-out gate asks for
missing is clocked out as the session ends. The Cursor watchman covers the rest: it revives a shift
whose turn ended early, and when every box is ticked and no such record is missing, a stop-work order
is present, or the deadline has passed, and the bound session is gone or idle, it runs the same
ending as the stop hook. A conversation held
over Cursor's Agent Client Protocol server (`agent acp`), as the app's chats are, runs no hook at
all and loads no plugin. The app tells such a chat where the skills of the Nightshift copy installed in
Cursor are, and the chat reads the one it is asked to use. A plan room opened from it holds back no
command: the chat plans because the skill says so. A project
`.cursor/hooks.json` is a separate source and is not required. One that points at
Nightshift's own hook scripts runs those hooks a second time, so Setup does not write
that file. Remove it while the plugin is installed; Doctor names the file.
Cursor also loads a Nightshift copy installed for Claude Code. When both copies
fire for one event, the first whose process is still answering does the work.
The other waits for that reply: it gives the same reply when the reply refuses
a tool call or a stop, and prints nothing when the reply only adds words. A
Claude Code copy alone in Cursor still guards the shift: Cursor keeps no
record that the Cursor copy will run this event, so that copy never steps
aside on the Cursor copy's mere presence.

Antigravity is a fourth front door (`.antigravity-plugin`, the shared skills, and the plugin-root
`hooks.json`). Its `PreToolUse` hook runs the hardhat, `ask_question` included; `PostToolUse` runs the
pulse; `Stop` runs the clock-out gate, which holds an open shift with `continue`. A turn the owner
cancels (`USER_CANCELED`) is released like Escape. `SessionStart` only says when the core
is not installed. Antigravity names no project variable, so the hooks read the workspace from the
payload's `cwd`. Its watchman resumes the bound conversation with
`agy --conversation <id> -p` and falls back to a fresh `agy -p`. Antigravity hands the model no
context after a tool call and tells of no compaction, so the contract and the gates come with each item, and
its hooks report no token use, so receipts show usage as unavailable.

The differences among the hosts are in recovery evidence. Claude Code exposes Escape,
clean session-end, process, transcript, pulse, and API-error signals. Codex exposes SessionEnd
(reason `other`), pulse, process, rollout activity, and the API-error turn signature with its
usage-limit reset time, but not Escape. Antigravity liveness is pulse plus transcript growth plus
recorded process. Cursor liveness is pulse plus recorded pid plus transcript growth plus lease pid;
an empty pid is never death by itself.
Same-conversation Codex recovery also depends on a resumable identity recorded before the original
process disappears.

Claude's initial interactive lease can include the CLI ancestor's pid and process start time.
On POSIX, Codex's hook payload cannot prove equivalent process ancestry, so its initial lease is
scoped to the bound session; the watchman's private generation nonce supplies the process fence
once recovery begins. Native Windows hooks can walk the Codex process ancestry and record the
same PID/start-time pair when the operating system exposes it.

Nightshift keeps the working state on disk, independent of each host's conversation history, so a
shift continues even when that history is lost or compacted.

## Workspaces and repositories

Nightshift resolves two locations and persists both decisions:

- the **state workspace** owns `.nightshift/`;
- the **work target** is the folder that receives inspection, edits, and verification. In
  **repository** mode it is a Git repository (stack detection, gates, commits). In **workspace** mode it is
  several of them, worked by one shift. In **artifact** mode it is a persistent non-Git folder. The path is
  stored in `.nightshift/runtime/work-target` and the mode in `.nightshift/runtime/work-mode` (`repository` when that file is absent). A plugin or
  marketplace manifest may sit at a repository work-target root or under `plugins/<name>/`.

The storage location is `.nightshift/` in the workspace unless [another one was
chosen](setup.md#keep-the-records-in-another-folder). Your own project list is asked first, then the
project's `.nightshift-link`, then `.nightshift/`. A choice that leads nowhere is an error with its reason,
never a step to the next one. State resolution never searches parent or sibling folders. Work-target resolution accepts the
opened repository or exactly one immediate, non-hidden child repository. A symlinked child is not treated as a nested checkout. Several candidates require an
explicit choice.

### Repository root (supported)

Open a repository directly to keep local state at its root:

```text
repo/                  ← state workspace and work target
├── .git/
└── .nightshift/       ← gitignored records
```

Setup may create an optional local receipts repository inside `.nightshift/`; it never adds a
remote. Give that repository a remote yourself and its records are [shared with your
team](setup.md#share-the-records-from-a-repository-of-their-own).

### Parent with one repository (supported)

For separation by construction, open a plain parent workspace with one repository:

```text
my-project/            ← workspace opened in the host
├── repo/              ← the repository that may eventually push
├── .nightshift/       ← local records and receipts
└── .claude/           ← local Claude Code settings, when used
```

Setup resolves the sole child repository once and persists its canonical path. Because
`.nightshift/` is outside that repository, its records cannot enter its history by mistake.

### Git worktree (supported)

An opened Git worktree resolves to its own top level, including when `.git` is a worktree pointer
file rather than a directory:

```text
feature-worktree/      ← state workspace and this worktree's work target
├── .git               ← Git-managed worktree pointer
└── .nightshift/
```

Each worktree uses its own state by default. To share an existing Nightshift workspace deliberately,
use the explicit link described below. A parent containing several worktrees is the same as any
multi-repository parent: Nightshift requires a selected work target instead of guessing.

### Parent with several repositories (selection required)

Setup shows the repositories of the folder and records the ones you choose. Start refuses to arm while that
choice is missing, or names a folder that is no longer a repository. Nightshift never selects the first
directory silently.

```text
workspace/
├── repo-a/
├── repo-b/
└── .nightshift/
```

One shift can work in all the repositories you choose, with a branch and a worktree in each:
[One shift across several repositories](repositories.md#one-shift-across-several-repositories).

### Persistent folder (artifact mode)

A local non-Git folder can be the work target when Setup proposes artifact mode and the owner
confirms. Typical uses are research, documentation, audits, and planning workspaces:

```text
notes/                 ← state workspace and artifact work target
├── research/
└── .nightshift/       ← the shifts; work-mode is artifact
```

`$NS/runtime/work-mode` contains `artifact`. `$NS/runtime/work-target` is the folder's canonical path. Setup
refuses `/workspace/scratch/` and any path under it — that ChatGPT workspace is disposable.
Start, Status, Doctor, Archive, Schedule, and workspace links read the same mode record. Existing
repository workspaces stay repository mode when `work-mode` is absent.

Artifact mode records item completion in the per-item receipt files under `$NS/shifts/<shift>/receipts/`, and the
stall guard treats a new receipt the way it treats a commit. Doctor reports how many receipts exist
and names the newest. When the receipts path is not a usable folder, Doctor offers to replace it,
and Start, Hunt, Quality and Schedule refuse to begin until it is fixed. Archive files a ticked
item's receipt with the shift and keeps an open item's receipt live.
Repository mode follows the contract's commit policy: per-item commits, a coherent batch, or
uncommitted work when requested.

Cited reports in that folder follow `cited-research.md`, whose rules the agent checks against
the source manifest before it ticks. Hunt's SEO audit,
documentation writing, and research-synthesis entries inherit that contract. Entries that need a
repository are skipped in a plain folder; [Shift modes](shift-modes.md#tools-and-workspaces) lists
them.

### Storage location of another name or place

The same project with its records outside it, in a folder of your choice:

```text
shop/                  ← state workspace and work target
├── .git/
└── .nightshift-link   ← one line: ../records/shop
records/
└── shop/              ← the shifts and records
```

`ns records-folder` [moves them there](setup.md#keep-the-records-in-another-folder). A link Git tracks holds a
relative path that counts from the main checkout, so each clone and each worktree of it finds the same
folder.

### Linked task root (explicit opt-in)

If the host task and state workspace must be different folders, create one explicit link:

```bash
ns link-workspace \
  --host-root /absolute/task/root \
  --workspace /absolute/nightshift/workspace
```

Native Windows runs the same verb: `ns.ps1 link-workspace` with `--host-root` and `--workspace`.

The task root receives a machine-local `.nightshift-link`, excluded through Git's local
`info/exclude` when applicable. This file is a trust boundary: it must be a regular file—not a
symlink—with exactly one path, absolute or from the folder the link is in, to an existing workspace or records
folder. Blank extra lines, missing targets, symlinks, and targets that hold no records fail closed, and a
link that came through Git and leads outside the project waits until you accept it.

The linked workspace becomes authoritative for every state read and write; no state is copied.
The link does not choose the code repository—that remains the linked workspace's persisted
`.nightshift/runtime/work-target`. Project settings stay at the host task root.

Remote SSH and devcontainers use these same layouts only when the host process, plugin, repository,
state workspace, hooks, and watchman all run inside the remote environment. The reproducible matrix
and the refused split-runtime boundary are in [Remote environments](remote-environments.md#remote-ssh-and-devcontainers).

## What is enforced, and what is yours

- **Enforced by hooks:** when the agent may stop, and which configured commands, paths, secrets and
  commit identities are denied during the shift. These hold in every permission mode.
- **Yours to verify:** each item's checks and your review decide whether a ticked item is good.
  Setup never invents project tooling; with no tests or lint, the item's definition of done carries
  the verification.
- **Cost:** a stuck finite shift is held and flagged for you by default. A deadline bounds the shift,
  an [item budget](item-budgets.md#item-budgets) bounds one item, and `stallMax` clocks out after a
  number of stuck attempts.
- **Pushing:** nothing blocks a push unless you add it to the rules, such as `git push` in
  `forbiddenCommands`.
- **Hardening, not a sandbox:** command rules match command text. They keep a cooperative agent
  inside your boundaries; for isolation, use the host's sandbox or a container.
- **Permissions:** an unattended shift cannot click an approval prompt, so set the host's
  permissions before you leave.

Continue with the [first-night safety checklist](first-night-checklist.md#first-night-safety-checklist),
[Shift modes](shift-modes.md#shift-modes), the
[owner knobs](knobs.md#owner-knobs), or the [command reference](commands.md#command-reference).

---

[Choose the rules for your project](knobs.md#owner-knobs) · [Documentation index](README.md#documentation)
