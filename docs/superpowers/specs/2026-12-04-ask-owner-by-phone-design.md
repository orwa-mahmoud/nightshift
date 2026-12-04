# Ask the owner by phone before parking — design

Date: 2026-12-04 · Status: draft for owner approval

## Intent

An owner who arms a shift and walks away for hours gets every owner decision parked with a
default; they read the choices the next morning, after the work is built on them. Some owners would
rather be asked when they can be: a phone ping, a reply from the Claude (or other host) mobile app,
and the shift takes the answer. When nobody answers within a short window, the shift does exactly
what it does today and says it tried.

## Behaviour, as agreed

- **Off by default.** With the feature off, nothing changes: park, don't ask.
- **On:** when the agent reaches a decision that is genuinely the owner's, it
  1. records it in `inbox/parking-lot.md` as usual, with the default it would choose, marked as
     waiting for the owner;
  2. sends a phone notification through the host's own channel;
  3. **keeps working on other items** (owner's choice: no idle waiting);
  4. if the owner replies in time, applies the reply as the owner's decision (reworking anything
     already built on the default);
  5. if 10 minutes pass with no reply, applies the default and replaces the waiting marker with a
     note in plain words: *"Sent you a notification in the app and waited 10 minutes; no reply, so
     I went with the default."* The entry stays **open** (no disposition), so it still surfaces at
     the next Start and in the morning receipt and the owner can still answer it.
- **Hosts:** Claude Code and every other host that can reach the owner's phone and carry a reply
  back into the session. Where a host cannot, the shift behaves as it does today.

## Goals, non-goals, anti-goals

- Goal: the owner can steer real decisions from their phone during an unattended shift.
- Goal: zero change for owners who leave it off.
- Non-goal: interactive interviews. The agent still decides everything it can reversibly decide
  itself; only decisions that are genuinely the owner's ping.
- Non-goal: widening the shift's authority from the phone. A reply chooses among options inside
  the existing boundary; it never authorises publishing, merging, deploying, deleting production
  data, spending money or licensing changes. Those stay governed by the punch list.
- Non-goal: a Nightshift-run listener, server, bot or webhook for replies.
- Anti-goal: a shift that sits idle waiting on the phone. Failing to do other work while a ping is
  pending is a failure even if the answer arrives.
- Anti-goal: notification spam. A ping the owner did not need costs more than a parked decision.
- Anti-goal: opening the host's built-in question box (`AskUserQuestion` etc.). It blocks the
  session, has no timeout, and its phone rendering is unreliable.

## Constraints (from AGENTS.md and the codebase)

- The model decides; the runtime does only what a model cannot. Holding a deadline is the
  runtime's job; judging which decision deserves a ping, sending it, and applying an answer are the
  model's, guided by skill text.
- Instruct, don't police: the deadline is delivered as a short pulse notice, not a check.
- One source of truth: the waiting state lives on the parking-lot entry itself; the setting lives
  once in `rules.json`.
- No new runtime or installation channel; Bash 3.2 and the PowerShell port both carry the runtime
  half.
- Nothing is published by default: the feature is opt-in, and a notification leaves the machine
  only through a channel the owner has already connected (Remote Control or a host mobile
  pairing).

## Host capability (researched 2026-12-04)

| Host | Phone ping | Reply reaches the CLI session |
| --- | --- | --- |
| Claude Code | `PushNotification` tool; reaches the phone when Remote Control is connected | Yes: a chat message typed in the Claude app arrives as an ordinary prompt |
| Codex | Official phone control is via the Codex desktop app (macOS), not the CLI | Not officially for CLI shifts |
| Cursor | iOS app pings when an agent needs input; `/remote-control` is desktop-side | CLI support still a feature request |
| Antigravity | Nothing found | No |

The design is host-neutral: it works on any host that has a ping channel and a reply path, and
degrades to today's parking on the rest. Claude Code is the host that works end to end today.

## Approaches

- **A. Ping, park provisionally, keep working — chosen by the owner.** Described below. Fits
  "keep working", uses existing host channels, and the runtime only holds a timer.
- **B. Allow the question box with a timeout.** Rejected: the box blocks the session (contradicts
  keep-working), no host exposes a timeout, and phone answers to `AskUserQuestion` have open bugs.
- **C. Owner's own notifier with a reply webhook (ntfy, Telegram, …).** Rejected: replies need a
  listener on the machine, i.e. a new runtime. `notifyCommand` is not reused either (see below).

## Design (approach A)

### Setting

A new block in `rules.json` (template, schema, Setup and Doctor), off by default:

```json
"askOwner": {
  "enabled": false,
  "waitMinutes": 10
}
```

Plus a session override env var following the existing pattern (`NIGHTSHIFT_ASK_OWNER=0|1`,
`NIGHTSHIFT_ASK_OWNER_WAIT=<minutes>`), documented in `docs/knobs.md`.

The four `toolDeny` question entries stay as they are: the question box stays closed in both
modes, because the ping replaces it.

### Parking-lot entry

The waiting state is one marker on the entry the agent already writes:

```
- Use soft-delete for accounts? · default: soft-delete with 30-day purge · waiting for owner · 2026-12-04
```

On reply: ` · answered by owner: <decision>` (existing convention). On timeout the agent replaces
`waiting for owner` with the agreed note:
` · Sent you a notification in the app and waited 10 minutes; no reply, so I went with the default.`

### Which decisions ping (owner's decision)

Only the agent's own **significant** calls where a wrong guess would be costly to undo: data
model, public API, behaviour users rely on, and similar. Routine choices that direct mode already
makes and logs (library picks, naming, internal structure) do not ping; they are recorded as
today. Actions outside the run-direct boundary (publish, merge, deploy, delete production data,
spend money, legal/licensing) do not ping either: they stay out of scope unless the punch list
authorises them, and a phone reply cannot authorise them.

### Who does what

**Model (skill text, `skills/nightshift/SKILL.md` "Park, don't ask" and the direct-mode decision
reference):**

- When `askOwner` is on and a decision is genuinely the owner's: write the entry with
  `waiting for owner`, send the ping, then continue on another open item.
- Ping text: one line under 200 characters, leading with the decision and the default, e.g.
  `nightshift: soft-delete or hard-delete accounts? default soft-delete in 10 min. reply here`.
- Claude Code: use `PushNotification`. If it reports *not sent* (no Remote Control, terminal
  watched, notifications off), do not wait: close the entry at once with
  `no reply channel: could not reach your phone, went with the default`.
- Other hosts: use the host's native notification tool if one exists; otherwise treat as
  not sent.
- A reply arrives as an owner prompt (or a `.nightshift/inbox/messages.md` entry, which already reaches the
  agent through the pulse). Apply it as the owner's decision, mark the entry answered, rework what
  the default touched.
- If no other item is workable while waiting, work the blocked item on the default (it is
  reversible by policy) rather than idling; rework if the answer differs.
- Before clocking out, no entry may still say `waiting for owner`: mark each one as timed out
  regardless of elapsed time, so a finished shift never leaves a dangling question. (Builder's
  call: this is skill text, not a gate check.)

**Runtime (pulse hook, `hooks/shared/pulse-core.sh` + PowerShell twin):**

- On each pulse, when `askOwner.enabled`, scan the run's `parking-lot.md` for bullets carrying
  `waiting for owner`. Record the first-seen time of each (keyed by a hash of the bullet's question
  text) in a run state file, e.g. `run/.ask-owner-seen`, registered in `lib/state-layout.tsv`.
- When now ≥ first-seen + `waitMinutes`, emit one pulse notice for that entry:
  *"No reply from the owner on '<question>' after 10 minutes. Apply your default and close the
  entry with the no-reply note."* Emit it once; forget the key when the marker is gone.

`notifyCommand` is **not** used by this feature (my call): it is one-way, so a question sent
through it has no reply path, and the pulse would fire it before the model knows whether the host
ping reached the phone, producing a ping per question on hosts with no reply channel. It stays the
shift-end ping, unchanged.

The timer counts from the pulse that first saw the marker, not from a time the model writes, so
the model never does clock arithmetic and the deadline survives a crash and revival.

### Revival and edge cases

- A shift revived headlessly by the watchman is not connected to Remote Control: the ping reports
  not sent, so the agent parks at once. Entries still waiting from before the crash keep their
  first-seen time and time out normally.
- STOP: a stop-work order releases at once; waiting entries stay as they are, which is the record.
- Owner answers after the timeout: the entry is already closed; the reply is treated like any
  late answer to a parked decision (existing "Messages from the owner" flow), and the agent applies
  it if work is still in progress.
- Several decisions at once: one ping each. The skill text keeps the bar high (only genuinely the
  owner's decisions) to avoid spam.

## Files likely touched

- `plugins/nightshift/config/nightshift-rules-template.json`, `nightshift-rules.schema.json`
- `plugins/nightshift/skills/nightshift/SKILL.md`, `references/shift/direct-mode-decisions.md`
- `plugins/nightshift/skills/setup/SKILL.md`, `skills/start/SKILL.md` (Start states whether pings
  are on and, on hosts with no ping channel, that they will fall back to parking)
- `plugins/nightshift/hooks/shared/pulse-core.sh`, `plugins/nightshift/lib/state-layout.tsv`,
  rules reading in `lib/lib.sh`; PowerShell equivalents under `lib/Nightshift.*.ps1`
- `docs/knobs.md`, `docs/how-it-works.md` ("Questions, stalls, and deadlines")
- Tests: a new `tests/ask-owner.bats` (timer, once-only notice, key forgetting, notifyCommand never run,
  disabled = silent), plus schema/template tests and the Windows twin.

## Calls made without the owner (check these)

- Timed-out entries stay open rather than receiving a disposition.
- `notifyCommand` is left out of the feature.
- With no other workable item, the blocked item proceeds on its default instead of idling.
- The timer starts from the pulse that first sees the marker.

## Left to the builder

- How the shift session learns the setting (e.g. Start states it, or a pulse notice), whether it
  is read live or frozen at arming, how helper runs sharing a parking lot behave, and how replies
  are matched when several questions are pending.

- Exact marker wording and the state-file format, provided they stay single-source.
- Env var names, if the existing override naming suggests better ones.
- How Doctor reports the setting.

## Follow-up: phone setup in one question (2026-12-04)

Status: approved by the owner as the "one-question version". Plan:
`docs/superpowers/plans/2026-12-04-ask-owner-phone-setup.md`.

### Intent

Turning `askOwner.enabled` on is not enough on Claude Code: a ping reaches the phone only while the
session is connected to Remote Control and "Push when Claude decides" is on. An owner who does not
know that gets every question closed with the not-sent note. The owner's whole effort should be
one yes.

### Behaviour, as agreed (Claude Code only)

When the owner turns phone questions on in Setup or Customize:

1. Nightshift sets `"agentPushNotifEnabled": true` in the project's `.claude/settings.local.json`,
   without asking.
2. It asks one question, once: phone questions need Remote Control on for all the owner's Claude
   Code sessions, which makes every session in every project visible from their phone; turn it on?
   Yes sets `"remoteControlAtStartup": true` in the owner's user settings (`~/.claude/settings.json`)
   and touches no other key. No writes nothing, names `/remote-control` and `claude --rc` for one
   session, and is not asked again unless the owner raises it.
3. Start, with phone questions on, says in one `warn` line what is not in place and never refuses.
   Doctor reports the same as facts.

Other hosts, and a shift with the setting off, are unchanged.

### Constraints

- Facts from the Claude Code documentation: a `true` for `remoteControlAtStartup` counts only in
  user or managed settings, while a `false` in project settings is honoured; it is ignored while
  `DISABLE_TELEMETRY` or `DO_NOT_TRACK` is set unless the `/config` toggle was turned on by hand;
  `agentPushNotifEnabled` is read from any settings file, and when unset falls back to a value
  saved with the account; pushes go out only while Remote Control is connected; headless sessions
  are not supported. No command or plugin interface sets these keys.
- Nightshift writes no Claude Code settings file today. Setup's rule stands: it never writes
  permission modes, allowlists or approval settings. These two keys are the only ones it may set.
- The user-scope key is never written without the owner's yes in that conversation.

### Calls made (check these)

- **The write is skill text, not a runtime writer.** The brief expected an existing settings writer
  to reuse; there is none (the old sync of `NIGHTSHIFT_*` env keys into local settings was removed,
  and the host descriptors only read these files). An instruction does the job: Customize already
  tells the model how to edit `rules.json` (keep a copy, change only the named key, check that it
  still parses, put the copy back on failure), and the same rule covers two one-key edits made once.
  A runtime writer would be the first Nightshift code to write outside the workspace, for a file
  Claude Code itself rewrites. The host's own permission prompt for a file outside the project
  shows the owner the change, and when the edit is refused or the file does not parse the model
  names the `/config` toggle instead.
- **The procedure lives once**, in the Claude Code host page
  (`references/hosts/claude.md`, "Phone questions"). Setup and Customize each carry one pointer
  sentence, so the host-neutral skills stay host-neutral.
- **The reading is runtime**, because Start and Doctor must report what the files say: one optional
  host function (`host_owner_ping_gaps` in `plugins/nightshift/hosts/claude.sh`, with its twin in
  `claude.ps1`) prints one plain sentence per thing not in place. Start joins them into one `warn`
  line; Doctor prints each as a fact. It reads the key with a text match, as the permission note
  beside it already reads the same files, so it needs no jq.
- **What is read.** `remoteControlAtStartup`: the user settings file only, plus a `false` in the
  project's two settings files. `agentPushNotifEnabled`: local, then project, then user settings;
  the first file that sets it decides. Managed settings, the account-saved value, the legacy
  home-folder file older versions used, and a session connected by hand cannot be seen, so the wording says what the
  files say ("not set in …, so pushes may be off") and never that the ping will fail.
- **No record of the question.** It is asked at the moment `askOwner.enabled` goes from off to on,
  and skipped when the user setting is already `true`. A decline is not stored: the absent key is
  the fact, and Start's line reminds a decliner to connect the session. Nothing new to keep in step.
- **Turning phone questions off changes neither file.** Nightshift cannot tell its own
  `agentPushNotifEnabled` from one the owner set, and the Remote Control setting serves every
  project. The skill says in one line that both are still set and that `/config` turns them off.
- **`NIGHTSHIFT_ASK_OWNER=1` skips Setup**; Start's `warn` line is what covers it.
- **Telemetry variables**: named in `docs/knobs.md` and in the host page (the model says so after a
  yes when either is set). Start's line stays short and does not test the environment.
- **Setup's "do not ask a second round"** stays true for the defaults; this question is the one
  follow-up, asked in the turn that applies them, and only on Claude Code.
