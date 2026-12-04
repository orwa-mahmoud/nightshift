# Ask the Owner by Phone Before Parking — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An opt-in `askOwner` setting lets a shift ping the owner's phone for a significant owner decision, keep working, and fall back to its parked default after 10 minutes with no reply.

**Architecture:** The model does the judging, pinging and applying, guided by skill text. The runtime only holds the deadline: each pulse scans the run's parking lot for open entries marked `waiting for owner`, remembers when it first saw each one in `run/.ask-owner-seen`, and emits one notice per entry when the wait has passed. Start's preflight tells the session whether the feature is on and which tool pings on this host.

**Tech Stack:** Bash 3.2 and awk (no jq or Python on the hook path), PowerShell 5.1/7 twins, JSON Schema, Bats, Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-04-ask-owner-by-phone-design.md`

## Global Constraints

- **No git commits.** The owner commits. No task has a commit step; do not run `git commit`, `git add` or `git stash`.
- Portable Bash 3.2: no bashisms newer than 3.2, no GNU-only flags. awk programs live in their own `lib/*.awk` file, never inline.
- The armed lifecycle runs without Python or jq (`tests/armed-no-python-jq.bats`): everything the pulse calls is bash and awk only.
- PowerShell twins run on Windows PowerShell 5.1 and PowerShell 7.
- In Bats, end every `[[ ]]`, `(( ))` and `!` statement with `|| false` (`tests/bats-assertions.bats` rejects the bare forms).
- No new runtime, listener, verb or install channel. Hosts: Claude Code, Codex, Cursor, Antigravity.
- Shipped default is exactly `"askOwner": { "enabled": false, "waitMinutes": 10 }`. With it off a shift behaves as today: no notice, no state file, no preflight line. Doctor's one fact line is the only new output.
- The four `toolDeny` question entries are not touched. `notifyCommand` is not used by this feature.
- Marker text on a parking-lot entry: `waiting for owner`. It is not a disposition, so the entry stays open.
- No-reply note (replaces the marker; the entry stays open): `Sent you a notification in the app and waited <N> minutes; no reply, so I went with the default.`
- Not-sent note: `no reply channel: could not reach your phone, went with the default`
- Pulse notice: `No reply from the owner on '<question>' after <N> minutes. Apply your default and close the entry with the no-reply note.` (`minute` when N is 1.)
- Env overrides: `NIGHTSHIFT_ASK_OWNER=0|1`, `NIGHTSHIFT_ASK_OWNER_WAIT=<minutes>`.
- Each value, message and rule lives in one file per runtime. Do not edit `CHANGELOG.md` or `plugins/nightshift/.claude-plugin/plugin.json`.
- `bats` and `pwsh` may be missing on the machine: if a verification command cannot run, say so in the report and never claim it passed.

## Review Focus

1. **A rules file from before this feature, or one with bad values** (`askOwner` absent, `"enabled": "yes"`, `"waitMinutes": 0`): the feature is off or waits 10 minutes, and every other hook still reads the file. Pinned in Task 1.
2. **Awkward entry text**: an apostrophe or tab in the question, the marker on a wrapped continuation line, CRLF line endings. The entry is still timed and the notice quotes the first line's question. Pinned in Tasks 2 and 3.
3. **Two entries with the same question, or a question reworded while waiting**: one timer and one notice per distinct question; a reworded entry starts a fresh timer and the old one is forgotten. Pinned in Task 2.
4. **A damaged or hostile state file** (non-numeric time, a symlink, an unwritable folder) **or two pulses at once**: the pulse stays silent rather than failing the hook, never writes through a link, and never gives the same notice twice. Pinned in Tasks 2 and 3.
5. **The setting turned off, a stop-work order, or a helper run while entries are waiting**: no notice, and the state file is left as it is. The skill's clock-out rule closes the entries. Pinned in Tasks 2 and 5.

---

## File map

| File | Change |
| --- | --- |
| `plugins/nightshift/config/nightshift-rules-template.json`, `nightshift-rules.schema.json` | the `askOwner` block |
| `plugins/nightshift/lib/rules-read.awk` | accept the `askOwner` block (an unknown nested object fails the whole file with `unexpected nesting`) |
| `plugins/nightshift/lib/messages.sh` | setting readers, the marker constant, the timer notice |
| `plugins/nightshift/lib/inbox-entries.awk` | `op=waiting` |
| `plugins/nightshift/lib/state-layout.tsv` | the `ask-owner-seen` key |
| `plugins/nightshift/hooks/shared/pulse-core.sh` | `ns_pulse_notices` carries the notice |
| `plugins/nightshift/lib/Nightshift.08.ps1`, `Nightshift.07.ps1` | PowerShell twins |
| `plugins/nightshift/hosts/claude.sh`, `hosts/README.md` | `NS_HOST_OWNER_PING` |
| `plugins/nightshift/runtime/start-preflight.sh`, `doctor.sh`, `runtime/windows/start-preflight.ps1`, `doctor.ps1` | the `ask-owner` verdict and the Doctor fact |
| `plugins/nightshift/skills/nightshift/SKILL.md`, `references/shift/direct-mode-decisions.md`, `references/shift/state-map.md`, `skills/start/SKILL.md`, `skills/setup/SKILL.md`, `skills/customize/SKILL.md` | model guidance |
| `docs/knobs.md`, `docs/how-it-works.md` | owner documentation |
| `tests/ask-owner.bats` (new), `tests/rules-schema.bats`, `tests/fixtures/rules-schema/`, `tests/start-preflight.bats`, `tests/doctor.bats`, `tests/windows/pulse-logic.ps1`, `tests/windows/start-preflight-logic.ps1`, `tests/windows/doctor-logic.ps1` | tests |

`tests/ask-owner.bats` starts with `load helpers` and these helpers, used by every task:

```bash
PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
PULSE="$PLUGIN/hooks/shared/pulse-core.sh"
TEMPLATE="$PLUGIN/config/nightshift-rules-template.json"
Q='Use soft-delete for accounts?'

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
path() { lib ns_layout_path "$1/.nightshift" "$2"; }            # <project> <layout-key>
notice() { lib ns_ask_owner_notice "$1/.nightshift" "$1"; }      # <project>
turn_on() { jq '.askOwner.enabled = true' "$1/.nightshift/rules.json" >"$1/r.tmp" && mv "$1/r.tmp" "$1/.nightshift/rules.json"; }
park() { # <project> <question> — one waiting entry below the rule
  local f; f="$(path "$1" parking-lot)"; mkdir -p "${f%/*}"
  [ -f "$f" ] || printf '# Parking Lot\n\n---\n\n' >"$f"
  printf -- '- %s · default: soft-delete with 30-day purge · waiting for owner · 2026-12-04\n' "$2" >>"$f"
}
age() { # <project> <seconds> — move every first-seen time back
  local f; f="$(path "$1" ask-owner-seen)"
  awk -F'\t' -v OFS='\t' -v s="$2" '{ $1 -= s; print }' "$f" >"$f.t" && mv "$f.t" "$f"
}
```

`new_project` (from `tests/helpers.bash`) gives an armed site whose `rules.json` is the shipped template. Resolve every state path with `path`, never a literal.

---

### Task 1: The `askOwner` setting

**Files:**
- Modify: `plugins/nightshift/config/nightshift-rules-template.json` (after `"notifyCommand"`), `plugins/nightshift/config/nightshift-rules.schema.json` (after the `notifyCommand` property)
- Modify: `plugins/nightshift/lib/rules-read.awk:1439-1441` (the list of blocks parsed by `parse_settings_object`)
- Modify: `plugins/nightshift/lib/messages.sh`, `plugins/nightshift/lib/Nightshift.08.ps1` (beside `Get-NSMessageNotice`)
- Create: `tests/ask-owner.bats`, `tests/fixtures/rules-schema/askOwner-unknown-field.json`, `askOwner-waitMinutes-zero.json`, `askOwner-enabled-string.json`
- Test: `tests/rules-schema.bats`, `tests/windows/pulse-logic.ps1`

**Interfaces:**
- Produces (bash): `ns_ask_owner_enabled <project>` — status 0 when on. `ns_ask_owner_wait <project>` — prints whole minutes, always 1 or more.
- Produces (PowerShell): `Test-NSAskOwnerEnabled -Workspace <path>` → `[bool]`; `Get-NSAskOwnerWaitMinutes -Workspace <path>` → `[int]`.

- [ ] **Step 1: Write the failing tests**

In `tests/ask-owner.bats`:

```bash
@test "the template ships askOwner off with a 10 minute wait, and the reader still loads it" {
  jq -e '.askOwner == {"enabled": false, "waitMinutes": 10}' "$TEMPLATE" >/dev/null
  run bash -c '. "$1"; ns_rules_load "$2" && ns_rules_get_in "$2" askOwner waitMinutes' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = 10 ]
  p="$(new_project ask-default)"
  run lib ns_ask_owner_enabled "$p"
  [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
}

@test "a rules file without the block, or with bad values, reads as off and 10 minutes" {
  p="$(new_project ask-absent)"
  jq 'del(.askOwner)' "$TEMPLATE" >"$p/.nightshift/rules.json"
  run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
  [ "$(lib rule "$p" watchMinutes "")" = 10 ]          # the rest of the file still reads
  jq '.askOwner = {"enabled": "yes", "waitMinutes": 0}' "$TEMPLATE" >"$p/.nightshift/rules.json"
  run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
}

@test "the file turns it on, and the session overrides win over the file" {
  p="$(new_project ask-env)"
  turn_on "$p"
  lib ns_ask_owner_enabled "$p"
  NIGHTSHIFT_ASK_OWNER=0 run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  cp "$TEMPLATE" "$p/.nightshift/rules.json"
  NIGHTSHIFT_ASK_OWNER=1 lib ns_ask_owner_enabled "$p"
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=3 lib ns_ask_owner_wait "$p")" = 3 ]
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=soon lib ns_ask_owner_wait "$p")" = 10 ]
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=0 lib ns_ask_owner_wait "$p")" = 10 ]
}
```

In `tests/rules-schema.bats`: add `askOwner` to the key loop of "the rules schema is valid JSON and describes the shipped keys", and the three new fixture names to the loop of "unknown properties, wrong types, and invalid values are rejected". Each fixture is the valid three-entry `toolDeny` object from the "partial owner file" test plus one bad block: `{"enabled": false, "waitMinutes": 10, "channel": "sms"}`, `{"enabled": true, "waitMinutes": 0}`, `{"enabled": "yes", "waitMinutes": 10}`.

In `tests/windows/pulse-logic.ps1` (same `Expect-True` style, a site built from the shipped template): off and 10 by default; on after `$rules.askOwner.enabled = $true`; `$env:NIGHTSHIFT_ASK_OWNER = '0'` beats the file and `'1'` beats a file that says false; `$env:NIGHTSHIFT_ASK_OWNER_WAIT = '3'` gives 3 and `'soon'` gives 10; a rules file with the block removed is off and 10. Clear both env vars in a `finally`.

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats tests/rules-schema.bats`
Expected: FAIL (`askOwner` missing from the template and schema; `ns_ask_owner_enabled: command not found`).

- [ ] **Step 3: Add the block to the template and the schema**

Template: `"askOwner": { "enabled": false, "waitMinutes": 10 }`. Schema property: `type: object`, `additionalProperties: false`, `enabled` boolean, `waitMinutes` integer with `minimum: 1`, each with a one-sentence description (what the shift does when on; that a missing block is off; that the wait is minutes before the default stands).

- [ ] **Step 4: Let the rules reader accept the block**

Add `key == "askOwner"` to the condition at `rules-read.awk:1439` that routes a block to `parse_settings_object`. Without this every reader of an owner file that has the block fails closed.

- [ ] **Step 5: Implement the readers**

`messages.sh`: read with `ns_rules_load` and `_ns_rules_row askOwner <field> ""`, the way `ns_retention_days` in `lib/state.sh` reads `retention`. Enabled: `NIGHTSHIFT_ASK_OWNER` of exactly `1` is on and exactly `0` is off; any other value falls through to the file, where only a JSON boolean `true` (row type `b`) is on. Wait: `NIGHTSHIFT_ASK_OWNER_WAIT` when it is a whole number above 0, else the file's value when it is one, else `10`.

`Nightshift.08.ps1`: the same rules, reading through `Get-NSRulesObject` as `Get-NSRetentionDays` in `Nightshift.02.ps1` does.

- [ ] **Step 6: Verify**

Run: `bats tests/ask-owner.bats tests/rules-schema.bats tests/rules-read.bats tests/rules-facts.bats tests/templates.bats tests/policy-preferences.bats tests/rule-profiles.bats tests/windows-pulse.bats`
Expected: all pass (`windows-pulse` skips its pwsh case when pwsh is absent).

---

### Task 2: The deadline, in the pulse (Bash)

**Files:**
- Modify: `plugins/nightshift/lib/state-layout.tsv` (after the `messages-seen` rows), `plugins/nightshift/lib/inbox-entries.awk`, `plugins/nightshift/lib/messages.sh`, `plugins/nightshift/hooks/shared/pulse-core.sh` (`ns_pulse_notices`)
- Modify: `plugins/nightshift/skills/nightshift/references/shift/state-map.md` (one row beside `.list-seen`)
- Test: `tests/ask-owner.bats`

**Interfaces:**
- Consumes: `ns_ask_owner_enabled`, `ns_ask_owner_wait` (Task 1).
- Produces: `NS_ASK_OWNER_WAITING='waiting for owner'` in `messages.sh`, the one bash copy of the marker.
- Produces: `ns_ask_owner_notice <nightshift-dir> <project>` — prints zero or more notice lines, newline-joined, no trailing newline; always status 0.
- Produces: layout key `ask-owner-seen`, rows `0 .ask-owner-seen`, `2 run/.ask-owner-seen`, `3 runs/*/run/.ask-owner-seen`, kind `file`, no `parent` reach.
- Produces: state file format, one line per waiting entry: `<first-seen-epoch>TAB<waiting|told>TAB<question>`. The question is the entry key `ns_inbox_keys` already defines (first line without `- `, cut at the first ` · `, trimmed). It is the last field so a tab inside it survives.

- [ ] **Step 1: Write the failing tests**

All in `tests/ask-owner.bats`. `DUE="No reply from the owner on '$Q' after 10 minutes. Apply your default and close the entry with the no-reply note."`

```bash
@test "off: a waiting entry is not timed and no state file is written" {
  p="$(new_project ask-off)"; park "$p" "$Q"
  run notice "$p"; [ "$status" -eq 0 ]; [ -z "$output" ]
  [ ! -e "$(path "$p" ask-owner-seen)" ]
}

@test "the first pulse records the entry and says nothing; one short of the wait is still silent" {
  p="$(new_project ask-first)"; turn_on "$p"; park "$p" "$Q"
  run notice "$p"; [ -z "$output" ]
  grep -q "$(printf '^[0-9][0-9]*\twaiting\t%s$' "$Q")" "$(path "$p" ask-owner-seen)"
  age "$p" 599
  run notice "$p"; [ -z "$output" ]
}

@test "after the wait the notice names the question, once" {
  p="$(new_project ask-due)"; turn_on "$p"; park "$p" "$Q"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$DUE" ]
  run notice "$p"; [ -z "$output" ]
}
```

Further tests, same style, each with the assertion that decides it:

| Test name | Setup | Assertion |
| --- | --- | --- |
| `the wait and the switch follow the session overrides` | file off, `NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=3`, age 180 | output ends `after 3 minutes. Apply your default and close the entry with the no-reply note.`; with `NIGHTSHIFT_ASK_OWNER_WAIT=1` and age 60 it says `after 1 minute.`; with the file on and `NIGHTSHIFT_ASK_OWNER=0` output is empty |
| `a question is forgotten once its marker is gone` | record, then replace `waiting for owner` in the file with the no-reply note from Global Constraints (N = 10) | after a pulse the state file has no row for `$Q` (or is gone); the entry is still listed by `lib ns_snag_open_lines "$(path "$p" parking-lot)"`; putting the marker back and aging 599 gives no notice |
| `an answered entry is forgotten even with the marker still on it` | record, append ` · answered by owner: hard-delete` to the entry, age 600 | output empty; no row for `$Q` |
| `two waiting entries each get a line, and one already told is not repeated` | park `$Q`, pulse, age 600, pulse (told); park `Rename the public id field?`, pulse, age 600 | last output is exactly the one line for the second question |
| `the same question twice is one timer and one notice` | park `$Q` twice, pulse, age 600 | output equals `$DUE` (one line); state file has one row |
| `a reworded question starts a fresh wait and the old one is forgotten` | record `$Q`, age 600, rewrite the entry's question to `Soft-delete accounts?` before pulsing | output empty; one row, for the new text, state `waiting` |
| `the marker on a wrapped line, an apostrophe and a tab in the question, and CRLF endings are all timed` | three sites: entry `- Keep the owner's legacy ids?` with ` · waiting for owner` on an indented second line; a question containing a literal tab; a parking lot written with `\r\n` | each gives its notice after age 600, quoting the first line's question with no `\r` in it |
| `text above the rule and a paragraph that is not a bullet are never timed` | `waiting for owner` in the header prose above `---` and in a stray paragraph below it | output empty; no state file |
| `a damaged or linked state file keeps the pulse silent and is never written through` | (a) rows `soon\twaiting\t$Q` and a line with no tabs; (b) the state path is a symlink to `$BATS_TEST_TMPDIR/elsewhere` | (a) status 0, no notice now, the entry is re-recorded with a numeric time; (b) status 0, output empty, `elsewhere` unchanged |
| `a held site lock leaves this pulse silent and the next one gives the notice` | due entry; create the lock with `lib ns_lock "$p/.nightshift"` before the pulse, `ns_unlock` after | first output empty and the row still says `waiting`; second output equals `$DUE` |
| `a stop-work order, a site that is not armed, and a helper run are silent` | due entry; then `: >"$(path "$p" stop)"`; separately remove the armed marker; separately a helper (`runs_site`, `helper_run` from `tests/helpers.bash`, `NIGHTSHIFT_RUN=<helper>`) | output empty each time and the state file is byte-identical before and after |
| `switched off mid-wait: silent, and the state file is left alone` | due entry, then `NIGHTSHIFT_ASK_OWNER=0` | output empty; state file byte-identical |
| `the timer never runs notifyCommand` | due entry, `NIGHTSHIFT_NOTIFY_CMD="touch $BATS_TEST_TMPDIR/rang"` through `ns_pulse_notices` | notice printed; `rang` does not exist |
| `the pulse carries the notice after the owner's messages and before the receipt lines` | due entry, an unseen owner message (`lib ns_message_append "$p/.nightshift" Owner hello`), an open punch-list item; call `bash -c '. "$1"; . "$2"; ns_pulse_notices "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$p"` | line numbers: `The owner sent this shift a message` < `No reply from the owner on` < `receipts: item` |
| `the timer path has no jq and no python` | — | `! grep -nE 'jq|python' "$PLUGIN/lib/messages.sh"` `|| false` |

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats`
Expected: the Task 1 tests pass; the new ones FAIL with `ns_ask_owner_notice: command not found`.

- [ ] **Step 3: Register the state file**

Add the three `ask-owner-seen` rows to `state-layout.tsv`. Add one row to the runtime-files table of `state-map.md`, in the column shape of the `.list-seen` row: `.ask-owner-seen` in `run/` · the pulse · when each parking-lot entry marked `waiting for owner` was first seen and whether its no-reply notice was given · the pulse drops a line once the marker is gone.

- [ ] **Step 4: Add `op=waiting` to `inbox-entries.awk`**

With `-v marker=<text>` and `-v dispositions=<alternation>`: print `entry_key()` of each entry below the first `---` rule (or anywhere when there is none) that is not `handled()` and whose text, joined the way `handled()` joins wrapped lines, contains ` · ` followed by the marker. Strip a trailing `\r` from the key. Document the op in the file's header comment.

- [ ] **Step 5: Implement `ns_ask_owner_notice`**

Return at once, touching nothing, unless: the armed marker exists, no stop file exists, `ns_ask_owner_enabled`, and this is not a helper run (`ns_layout_helper_field "$ns" "${NIGHTSHIFT_RUN-}" parent` fails — a helper shares its parent's parking lot, so only the parent run times it). Then, under `ns_lock`/`ns_unlock` (no lock: return silent):

1. List the waiting questions with `op=waiting`, de-duplicated in order. None waiting and no state file: return without creating one.
2. For each question: keep its existing row when the time is a whole number, else a new row `now`, `waiting`.
3. A `waiting` row with `now - first-seen >= wait * 60` prints the notice from Global Constraints and becomes `told`.
4. Rows for questions no longer waiting are dropped. Write the result to a temporary file beside the state file and `mv` it into place; refuse a state file that is a symlink (`[ -L ]`: return silent, write nothing). When no row is left, remove the file.

Every failure path returns 0 with no output: the pulse must never fail a tool call.

- [ ] **Step 6: Wire it into the pulse**

In `ns_pulse_notices` (`pulse-core.sh`) add `ask="$(ns_ask_owner_notice "$1" "$2")" || ask=""` and put `"$ask"` between `"$messages"` and `"$receipts"` in the join loop. Extend the function's comment to name it.

- [ ] **Step 7: Verify**

Run: `bats tests/ask-owner.bats tests/pulse-receipts.bats tests/item-budgets.bats tests/runtime-integrity.bats tests/state-file-roles.bats tests/skill-refs.bats tests/receipts-layout.bats tests/migrate-state.bats tests/armed-no-python-jq.bats tests/hook-fuzz.bats`
Expected: all pass.
Run: `tests/lint-shell.sh`
Expected: no findings.

---

### Task 3: The deadline, in the pulse (PowerShell)

**Files:**
- Modify: `plugins/nightshift/lib/Nightshift.08.ps1` (beside `Get-NSMessageNotice`), `plugins/nightshift/lib/Nightshift.07.ps1` (`Get-NSPulseNotices`)
- Test: `tests/windows/pulse-logic.ps1`, `tests/ask-owner.bats`

**Interfaces:**
- Consumes: `Test-NSAskOwnerEnabled`, `Get-NSAskOwnerWaitMinutes` (Task 1); the state file format and layout key of Task 2.
- Produces: `$script:NSAskOwnerWaiting = 'waiting for owner'` (the one PowerShell copy; its comment names `NS_ASK_OWNER_WAITING` in `lib/messages.sh`).
- Produces: `Get-NSAskOwnerNotice -NightshiftDir <path> -Workspace <path>` → `[string]`, lines joined with `` "`n" ``, empty when there is nothing to say. Never throws.

- [ ] **Step 1: Write the failing tests**

`tests/windows/pulse-logic.ps1`, one site per case, state path from `Get-NSLayoutPath $ns 'ask-owner-seen'`, aging by rewriting the first field:

- off → empty string and no state file;
- on, first call → empty and one row `<digits>`, `waiting`, question;
- aged 600 s → exactly `No reply from the owner on 'Use soft-delete for accounts?' after 10 minutes. Apply your default and close the entry with the no-reply note.`, and the next call is empty;
- marker replaced by the no-reply note → row gone, and the entry still open (`Test-NSReviewHandled` is false for it);
- answered entry → row gone, no notice;
- marker on a wrapped line, and a CRLF file → notice after aging, no `` `r `` in it;
- a row with a non-numeric time, and a state path that is a reparse point → empty string, no throw;
- a stop file present → empty string, state file unchanged;
- `Get-NSPulseNotices` puts the notice after the message notice and before the receipt lines.

`tests/ask-owner.bats`, the parity pattern `tests/pulse-receipts.bats` uses (`command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"`):

```bash
@test "both runtimes give the same notice for the same parking lot, and share one state file" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  p="$(new_project ask-parity)"; turn_on "$p"; park "$p" "$Q"; park "$p" "Keep the owner's legacy ids?"
  notice "$p"; age "$p" 600                       # bash records, PowerShell reads the same rows
  got="$(NS_MODULE="$PLUGIN/lib/Nightshift.psm1" NS_WS="$p" pwsh -NoProfile -NonInteractive -Command \
    '[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false); Import-Module $env:NS_MODULE -Force -DisableNameChecking; Get-NSAskOwnerNotice -NightshiftDir (Join-Path $env:NS_WS ".nightshift") -Workspace $env:NS_WS')"
  [ "$(printf '%s\n' "$got" | tr -d '\r' | wc -l | tr -d ' ')" -eq 2 ]
  [[ "$got" == *"No reply from the owner on '$Q' after 10 minutes."* ]] || false
  run notice "$p"; [ -z "$output" ]                # bash sees PowerShell's `told`
}

@test "the two runtimes carry the same marker" {
  grep -qF "NS_ASK_OWNER_WAITING='waiting for owner'" "$PLUGIN/lib/messages.sh"
  grep -qF "\$script:NSAskOwnerWaiting = 'waiting for owner'" "$PLUGIN/lib/Nightshift.08.ps1"
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats tests/windows-pulse.bats`
Expected: the marker test FAILS; with pwsh installed the logic suite and the parity test FAIL on `Get-NSAskOwnerNotice`.

- [ ] **Step 3: Implement `Get-NSAskOwnerNotice`**

Mirror `ns_ask_owner_notice` step for step, with the same guards (armed, no stop, enabled, not a helper via `Get-NSLayoutHelperField`). Find waiting entries with `Get-NSInboxBlocks` and `Test-NSReviewHandled`, keyed exactly as `Get-NSInboxKeys` keys them. Take the site lock the way `Invoke-NSPulseMarks` does (`Enter-NSMutex $NightshiftDir '.lock.d'`), skip a state file that is a reparse point (`Test-NSReparsePoint`), write with `Write-NSAtomicLines`, and wrap the body in `try`/`catch` returning `''`.

- [ ] **Step 4: Wire it into `Get-NSPulseNotices`**

Add `Get-NSAskOwnerNotice $NightshiftDir $Workspace`, cast to `[string]`, between the message notice and the receipts notice, and name it in the function's comment.

- [ ] **Step 5: Verify**

Run: `bats tests/ask-owner.bats tests/windows-pulse.bats tests/parity.bats tests/lib-modules.bats tests/windows-logic-runner.bats`
Expected: all pass, or the pwsh cases report `skipped: pwsh not installed`. Where pwsh exists also run `pwsh -NoProfile -NonInteractive -File tests/windows/pulse-logic.ps1` — exit 0, no `FAIL:` line.

---

### Task 4: Start says whether it is on; Doctor reports it

**Files:**
- Modify: `plugins/nightshift/hosts/claude.sh`, `plugins/nightshift/hosts/README.md`
- Modify: `plugins/nightshift/runtime/start-preflight.sh` (after the `warn questions` line, ~948), `plugins/nightshift/runtime/windows/start-preflight.ps1` (after ~1013)
- Modify: `plugins/nightshift/runtime/doctor.sh` (after the `watchMinutes` fact, ~503), `plugins/nightshift/runtime/windows/doctor.ps1` (~503)
- Test: `tests/start-preflight.bats`, `tests/doctor.bats`, `tests/windows/start-preflight-logic.ps1`, `tests/windows/doctor-logic.ps1`

**Interfaces:**
- Consumes: the Task 1 readers on both runtimes.
- Produces: host descriptor field `NS_HOST_OWNER_PING` — the name of the host tool that reaches the owner's phone and whose reply returns to the session; unset on a host with none. Claude Code: `NS_HOST_OWNER_PING='PushNotification'`. Codex, Cursor and Antigravity do not set it.
- Produces, from the preflight (nothing at all when the setting is off):
  - `ok ask-owner on: wait <N> minutes for a reply; ping with <tool>`
  - `warn ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual`
- Produces, from Doctor: fact `askOwner off`, or `askOwner on (wait <N> min)`.

- [ ] **Step 1: Write the failing tests**

`tests/start-preflight.bats` (uses that file's `setup_site` and `$PREFLIGHT`):

```bash
@test "ask-owner: silent when off, names the ping tool on Claude Code, and warns where no reply can come back" {
  p="$(setup_site preflight-ask-owner)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner'; then printf '%s\n' "$output"; return 1; fi
  NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 10 minutes for a reply; ping with PushNotification'
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=5 run bash "$PREFLIGHT" --project "$p" --host cursor
  printf '%s\n' "$output" | grep -qxF 'warn ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual'
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=5 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 5 minutes for a reply; ping with PushNotification'
}
```

`tests/doctor.bats`: in "a healthy armed site reports facts and never repairs" add `grep -q 'askOwner off'`; add a test that runs Doctor the same way with `NIGHTSHIFT_ASK_OWNER=1` and expects `askOwner on (wait 10 min)`.

`tests/windows/start-preflight-logic.ps1` and `tests/windows/doctor-logic.ps1`: the same four strings through the PowerShell scripts, in each file's existing invocation style.

`tests/ask-owner.bats`:

```bash
@test "only a host that can carry a reply back names a ping tool" {
  grep -qxF "NS_HOST_OWNER_PING='PushNotification'" "$PLUGIN/hosts/claude.sh"
  for h in codex cursor antigravity; do
    if grep -q 'NS_HOST_OWNER_PING' "$PLUGIN/hosts/$h.sh"; then return 1; fi
  done
  grep -qF '`NS_HOST_OWNER_PING`' "$PLUGIN/hosts/README.md"
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/start-preflight.bats tests/doctor.bats tests/ask-owner.bats`
Expected: the new tests FAIL (no `ask-owner` line, no `askOwner` fact, no descriptor field).

- [ ] **Step 3: Add the descriptor field**

`claude.sh`: the assignment above, beside `NS_HOST_QUESTION_TOOLS`, with a one-line comment. `hosts/README.md`: a table row after `NS_HOST_UNFENCED_QUESTIONS` — "The tool that reaches the owner's phone and whose reply returns to the session, for `askOwner`. Unset means the host has none and decisions are parked."

- [ ] **Step 4: Print the verdict and the fact**

Preflight, both runtimes, only when rules loaded and the setting is on: read the field the way `UNFENCED_QUESTIONS` is read on the lines above (`ns_host_field "$HOST_NAME" OWNER_PING`; `Get-NSHostDescriptor … ['OWNER_PING']`) and print the `ok` or the `warn` line. Doctor, both runtimes: one `fact` / `Add-NSFact` after the `watchMinutes` fact. Use the Task 1 readers so the env overrides apply.

- [ ] **Step 5: Verify**

Run: `bats tests/start-preflight.bats tests/doctor.bats tests/ask-owner.bats tests/windows-doctor.bats tests/windows-logic-runner.bats tests/shared-hook-cores.bats tests/codex-host.bats tests/cursor-host.bats tests/antigravity-host.bats tests/hook-entry.bats`
Expected: all pass (pwsh cases may skip). Where pwsh exists also run `pwsh -NoProfile -NonInteractive -File tests/windows/start-preflight-logic.ps1` and `…/doctor-logic.ps1` — exit 0.
Run: `tests/lint-shell.sh`
Expected: no findings.

---

### Task 5: Skill text — what the model does

**Files:**
- Modify: `plugins/nightshift/skills/nightshift/SKILL.md` ("Park, don't ask", "Ending the shift")
- Modify: `plugins/nightshift/skills/nightshift/references/shift/direct-mode-decisions.md`
- Modify: `plugins/nightshift/skills/start/SKILL.md` (section 5), `plugins/nightshift/skills/setup/SKILL.md` (Defaults table), `plugins/nightshift/skills/customize/SKILL.md` (section 2 list)
- Test: `tests/ask-owner.bats`

**Interfaces:**
- Consumes: the marker and notice wording (Global Constraints), the `ask-owner` verdict lines (Task 4).

- [ ] **Step 1: Write the failing tests**

```bash
SKILLS="$PLUGIN/skills"
flat() { tr '\n' ' ' <"$1" | tr -s ' '; }

@test "the shift skill carries the whole phone-question procedure, with the runtime's own marker" {
  s="$(flat "$SKILLS/nightshift/SKILL.md")"
  marker="$(bash -c '. "$1"; printf %s "$NS_ASK_OWNER_WAITING"' _ "$LIB")"
  [[ "$s" == *"· $marker"* ]] || false
  [[ "$s" == *'**Asking by phone.**'* ]] || false
  [[ "$s" == *'ask-owner on'* ]] || false
  [[ "$s" == *'under 200 characters'* ]] || false
  [[ "$s" == *'Sent you a notification in the app and waited <N> minutes; no reply, so I went with the default.'* ]] || false
  [[ "$s" == *'no reply channel: could not reach your phone, went with the default'* ]] || false
  [[ "$s" == *'answered by owner: <decision>'* ]] || false
  [[ "$s" == *'never idle'* ]] || false
  [[ "$s" == *'A helper never pings'* ]] || false
  [[ "$s" == *'The question tool stays closed'* ]] || false
  [[ "$s" == *'Before clocking out, close every entry still marked `waiting for owner`'* ]] || false
}

@test "direct mode says which decisions ping and that a reply cannot widen the boundary" {
  d="$(flat "$SKILLS/nightshift/references/shift/direct-mode-decisions.md")"
  [[ "$d" == *'data model, public API, behaviour users rely on'* ]] || false
  [[ "$d" == *'Library picks, naming and internal structure never ping'* ]] || false
  [[ "$d" == *'a phone reply cannot authorise them'* ]] || false
}

@test "Start relays the verdict, Setup offers the switch, Customize lists the knobs" {
  [[ "$(flat "$SKILLS/start/SKILL.md")" == *'`ask-owner` verdict'* ]] || false
  grep -qF '| Phone questions | off |' "$SKILLS/setup/SKILL.md"
  grep -qF '`askOwner.enabled`, `askOwner.waitMinutes`' "$SKILLS/customize/SKILL.md"
  # The shift skill stays host-neutral: the tool's name reaches the model through the preflight verdict.
  if grep -n 'PushNotification' "$SKILLS/nightshift/SKILL.md"; then return 1; fi
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats`
Expected: the three new tests FAIL.

- [ ] **Step 3: Add "Asking by phone" to `skills/nightshift/SKILL.md`**

Insert in "Park, don't ask", after the paragraph that ends "…merely because alternatives exist." and before "**Messages from the owner.**":

```markdown
**Asking by phone.** When Start's preflight said `ask-owner on`, a decision that is genuinely the
owner's gets one phone ping before its default stands. The question tool stays closed: the ping
replaces it. Only your own significant calls ping, the ones costly to undo if guessed wrong, as the
direct-mode decision policy lists them; routine choices are recorded as today. A helper never
pings; it parks. If you do not know what the preflight said (a revived session), it is off.

1. Write the entry in `$NS/inbox/parking-lot.md` with the default you would choose, and mark it
   ` · waiting for owner`.
2. Send one ping with the tool the verdict named: one line under 200 characters, the decision and
   the default first, e.g. `nightshift: soft-delete or hard-delete accounts? default soft-delete
   in 10 min. reply here`. One ping per decision, and none for a decision you can make yourself.
3. If the tool reports the ping was not sent, do not wait: replace the marker with
   ` · no reply channel: could not reach your phone, went with the default` and apply the default.
4. Otherwise keep working on another open item. With no other item workable, work the blocked item
   on its default and rework it if the answer differs; never idle.
5. A reply, as a prompt or as a message in `.nightshift/inbox/messages.md`, is the owner's decision: replace
   the marker with ` · answered by owner: <decision>` and rework what the default touched. When a
   reply could answer more than one waiting question, say so in your reply, name them, and keep the
   defaults until the owner says which. A reply chooses among options inside the shift's boundary;
   it never authorises publishing, merging, deploying, deleting production data, spending money or
   a licensing change.
6. When the pulse says there was no reply, apply the default and replace the marker with
   ` · Sent you a notification in the app and waited <N> minutes; no reply, so I went with the
   default.` The entry carries no disposition, so it stays open for the owner, and an answer that
   comes later is applied like any answer to a parked decision.

Before clocking out, close every entry still marked `waiting for owner` with the no-reply note,
however little time has passed.
```

In "Ending the shift", after its first paragraph, add one sentence: "No parking-lot entry may still say `waiting for owner` when you stop; close each as "Asking by phone" says."

- [ ] **Step 4: Add the ping rule to `direct-mode-decisions.md`**

Append:

```markdown
When the owner turned on asking by phone (`askOwner`), the significant choices among these — data
model, public API, behaviour users rely on, and others as costly to undo — are also sent to the
owner as one ping each, as "Asking by phone" in the nightshift skill says; the default still ships
when nobody answers. Library picks, naming and internal structure never ping. Actions outside the
boundary never ping either: a phone reply cannot authorise them.
```

- [ ] **Step 5: Start, Setup, Customize**

- `skills/start/SKILL.md`, section 5 "Heads-up", new last paragraph: "When the preflight printed an `ask-owner` verdict, tell the owner what it means in one line. `ok ask-owner on`: significant owner decisions are sent to their phone, and the default is applied after the stated minutes without a reply. `warn ask-owner`: this host cannot carry a reply back, so decisions are parked as usual."
- `skills/setup/SKILL.md`, Defaults table, new row after "Recovery": `| Phone questions | off | when on (`askOwner.enabled`), a shift pings the owner's phone for a significant owner decision, keeps working, and applies its default after `askOwner.waitMinutes` (10) with no reply; it needs a host that reaches the phone and carries the reply back, which today is Claude Code with Remote Control connected |`
- `skills/customize/SKILL.md`, section 2 list, new bullet after "Recovery and watching": `- **Asking by phone** — `askOwner.enabled`, `askOwner.waitMinutes`.`

- [ ] **Step 6: Verify**

Run: `bats tests/ask-owner.bats tests/skill-refs.bats tests/skill-paths.bats tests/state-file-roles.bats tests/walkthroughs.bats tests/one-sentence-start.bats tests/owner-customization.bats tests/shift-arming.bats tests/evals.bats`
Expected: all pass.
Run: `claude plugin validate . --strict`
Expected: validation passes.

---

### Task 6: Owner documentation

**Files:**
- Modify: `docs/knobs.md` (the `NIGHTSHIFT_*` table near line 225, and a new subsection at the end of "Tool rules")
- Modify: `docs/how-it-works.md` ("Questions, stalls, and deadlines")
- Test: `tests/ask-owner.bats`

- [ ] **Step 1: Write the failing test**

```bash
@test "the docs name the setting, both overrides, the default wait and the fallback" {
  k="$BATS_TEST_DIRNAME/../docs/knobs.md"; h="$BATS_TEST_DIRNAME/../docs/how-it-works.md"
  grep -qF '| `NIGHTSHIFT_ASK_OWNER` |' "$k"
  grep -qF '| `NIGHTSHIFT_ASK_OWNER_WAIT` |' "$k"
  grep -qF '### Ask the owner by phone' "$k"
  grep -qF '"askOwner": {' "$k"
  grep -qF 'waiting for owner' "$k"
  tr '\n' ' ' <"$h" | grep -qF '`askOwner`'
  tr '\n' ' ' <"$h" | grep -qF 'knobs.md#ask-the-owner-by-phone'
}
```

- [ ] **Step 2: Run it and see it fail**

Run: `bats tests/ask-owner.bats`
Expected: the new test FAILS.

- [ ] **Step 3: Write `docs/knobs.md`**

Two table rows after `NIGHTSHIFT_NOTIFY_CMD`:

- `NIGHTSHIFT_ASK_OWNER` — (rules file: `askOwner.enabled`) `1` turns asking by phone on for the session, `0` turns it off. Shipped **false**.
- `NIGHTSHIFT_ASK_OWNER_WAIT` — (rules file: `askOwner.waitMinutes`) minutes a shift waits for a reply before its default stands. Shipped **10**.

Subsection `### Ask the owner by phone`, at most a dozen lines, containing: the JSON block with the shipped values; what happens when on (entry marked `waiting for owner`, one ping, work continues, reply applied, default after the wait with the no-reply note, entry stays open for the morning); which decisions ping and that a reply never authorises anything outside the punch list's boundary; that the question tools stay denied; that it needs a host that reaches the phone and carries the reply back (Claude Code with Remote Control today) and parks as usual elsewhere and in a session the watchman revived; that `notifyCommand` stays the shift-end ping and is not involved.

- [ ] **Step 4: Write `docs/how-it-works.md`**

One paragraph in "Questions, stalls, and deadlines", after the `toolDeny` paragraph: with `askOwner` on, a significant owner decision is still parked with its default, and the shift also pings the owner's phone and keeps working; a reply in the host's app becomes the decision, and after `waitMinutes` without one the default stands and the entry says the shift tried. Link to the "Ask the owner by phone" section of `docs/knobs.md` (anchor `#ask-the-owner-by-phone`).

- [ ] **Step 5: Verify**

Run: `bats tests/ask-owner.bats tests/doc-refs.bats tests/contribution-map.bats tests/bad-night-template.bats tests/github-templates.bats tests/morning-receipt-docs.bats tests/workspace-docs.bats`
Expected: all pass.
Run: `claude plugin validate . --strict`
Expected: validation passes.

---

### Task 7: Repository-wide checks

**Files:** none changed, unless a check finds a defect in the work above.

- [ ] **Step 1: Shell lint**

Run: `tests/lint-shell.sh`
Expected: no findings.

- [ ] **Step 2: The full Bats suite**

Run: `bats -r tests/` (or `tests/run-parallel.sh` for the same coverage in six shards)
Expected: every test passes; pwsh-only cases may report skipped. A failure in a file this plan did not touch is still this plan's to explain: the template gained a key and the rules reader gained a block.

- [ ] **Step 3: Manifests**

Run: `claude plugin validate . --strict`
Expected: validation passes.

- [ ] **Step 4: Evals**

Run: `evals/run.sh`
Expected: passes. Its size budgets cover the Hunt and Quality skills and the shift catalog, none of which this plan edits; it is run because it is in CONTRIBUTING's table.

- [ ] **Step 5: Native Windows suite, where pwsh exists**

Run: `pwsh -NoProfile -NonInteractive -File tests/windows/run.ps1`
Expected: exit 0. Without pwsh, record "not run: pwsh not installed" and name the CI Windows job as the outstanding check.

- [ ] **Step 6: Report**

List each command above with its observed result, exactly as CONTRIBUTING asks. Name anything not run and why. Leave staging, the privacy lint (`python3 tests/lint-privacy.py`, which reads the staged tree) and committing to the owner.
