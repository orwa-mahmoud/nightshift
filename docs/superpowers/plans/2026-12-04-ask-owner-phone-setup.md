# Phone Setup in One Question — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When the owner turns phone questions on in Setup or Customize on Claude Code, Nightshift turns push notifications on for the project, asks one question about Remote Control for all sessions, and Start and Doctor say what is still not in place.

**Architecture:** The asking and the two one-key edits are skill text, kept once in the Claude Code host page and pointed to from Setup and Customize. The runtime only reads: one optional host function prints a sentence for each thing the settings files do not show, Start joins those into one `warn` line, and Doctor prints each as a fact. No runtime code writes a Claude Code settings file.

**Tech Stack:** Bash 3.2 (grep, no jq or Python), PowerShell 5.1/7 twins, Bats, Markdown skills.

**Spec:** `docs/superpowers/specs/2026-12-04-ask-owner-by-phone-design.md`, section "Follow-up: phone setup in one question (2026-12-04)".

## Global Constraints

- **No git commits.** The owner commits. No task has a commit step; do not run `git commit`, `git add` or `git stash`.
- Portable Bash 3.2, no GNU-only flags. PowerShell twins run on Windows PowerShell 5.1 and PowerShell 7.
- In Bats, end every `[[ ]]`, `(( ))` and `!` statement with `|| false` (`tests/bats-assertions.bats` rejects the bare forms).
- **No runtime code writes a Claude Code settings file.** The runtime reads them; the model edits them, as the host page says.
- The only keys Nightshift may set are `agentPushNotifEnabled` (project `.claude/settings.local.json`) and `remoteControlAtStartup` (the owner's user settings). The second is written only after the owner's yes in that conversation. Setup's rule about permission modes, allowlists and approval settings is not touched.
- Claude Code only. Codex, Cursor and Antigravity define no new function and print no new line. With `askOwner` off nothing new is printed anywhere.
- Start warns and never refuses for this. The existing `ok ask-owner on: …` and `warn ask-owner on, but …` lines, and the `askOwner on (wait <N> min)` fact, stay exactly as they are.
- The user settings file is `$CLAUDE_CONFIG_DIR/settings.json` when that variable is set, else `~/.claude/settings.json`. Below, `<U>` is that path, `<P>` is the project root the host opened, and `<file>` is the full path of the file that holds the value.
- Gap sentences, printed by the host function, one per line, in this order:
  - `Remote Control is not set to connect at startup in <U>, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc`
  - `remoteControlAtStartup is false in <file>, which keeps this project's sessions off Remote Control at startup`
  - `agentPushNotifEnabled is not set in <P>/.claude or <U>, so pushes may be off`
  - `agentPushNotifEnabled is false in <file>, so pushes are off`
- Start's line, one per run, only when at least one gap was printed: `warn ask-owner-phone <gaps joined with "; "> - Customize offers the fix`
- Doctor's facts, only when `askOwner` is on, for each host whose descriptor defines the function: `askOwner phone (Claude Code): <gap>` per gap, or with none `askOwner phone (Claude Code): Remote Control at startup and push notifications are set`. `Claude Code` is the descriptor's `NS_HOST_TITLE`, not a literal.
- The owner's question, word for word: `Phone questions reach you only while a session is connected to Remote Control. Turn it on for all your Claude Code sessions? Every session in every project will then show up in the Claude app on your phone.`
- Each sentence above lives in one file per runtime (`plugins/nightshift/hosts/claude.sh` and its `claude.ps1` twin; the question in the host page only). Do not edit `CHANGELOG.md` or `plugins/nightshift/.claude-plugin/plugin.json`.
- `bats` and `pwsh` may be missing on the machine: if a verification command cannot run, say so in the report and never claim it passed.

## Review Focus

1. **Honest wording.** The runtime cannot see managed settings, the value saved with the account, the legacy home-folder file older versions used, or a session connected by hand. Every sentence says what a file says, never that the ping will fail. Pinned in Task 1.
2. **Awkward settings files**: missing, empty, not JSON, CRLF, a symlink into a dotfiles folder, the key spelled with spaces around the colon. The reader never fails, never writes, and reads a broken file as "not set". Pinned in Task 1.
3. **Which file decides.** `agentPushNotifEnabled`: local, then project, then user; the first file that sets it wins, so a local `false` beats a user `true`. `remoteControlAtStartup`: a project `true` counts for nothing, a project `false` is reported. Pinned in Task 1.
4. **Silence where it does not apply**: setting off, any host but Claude Code, and everything already in place. Pinned in Task 2.
5. **The user file is never written silently, and nothing else in either file changes.** This is skill text; the tests pin that the words are there. Pinned in Task 3.

---

## File map

| File | Change |
| --- | --- |
| `plugins/nightshift/hosts/claude.sh`, `plugins/nightshift/hosts/claude.ps1` | the reader: `host_owner_ping_gaps` and its twin |
| `plugins/nightshift/hosts/README.md` | one row in "Optional functions" |
| `plugins/nightshift/runtime/start-preflight.sh`, `plugins/nightshift/runtime/windows/start-preflight.ps1` | the `ask-owner-phone` line |
| `plugins/nightshift/runtime/doctor.sh`, `plugins/nightshift/runtime/windows/doctor.ps1` | the facts |
| `plugins/nightshift/skills/nightshift/references/hosts/claude.md` | the "Phone questions" procedure |
| `plugins/nightshift/skills/setup/SKILL.md`, `plugins/nightshift/skills/customize/SKILL.md`, `plugins/nightshift/skills/start/SKILL.md` | one pointer or relay sentence each |
| `docs/knobs.md` | setup steps, the three `/config` toggles, the limits |
| `tests/ask-owner.bats`, `tests/start-preflight.bats`, `tests/doctor.bats`, `tests/windows/start-preflight-logic.ps1`, `tests/windows/doctor-logic.ps1` | tests |

Helpers added to `tests/ask-owner.bats`, used by Tasks 1 and 2:

```bash
# <project> <config-dir> — the gap sentences for that project and that user config folder
gaps() { CLAUDE_CONFIG_DIR="$2" bash -c '. "$1"; ns_host_call claude host_owner_ping_gaps "$2"' _ "$LIB" "$1"; }
cfg() { local c="$BATS_TEST_TMPDIR/cfg-$1"; mkdir -p "$c"; printf '%s' "$c"; }          # <name> → an empty user config folder
user_set() { printf '%s\n' "$2" >"$1/settings.json"; }                                   # <config-dir> <json>
local_set() { mkdir -p "$1/.claude"; printf '%s\n' "$2" >"$1/.claude/settings.local.json"; }  # <project> <json>
RC_ON='{"remoteControlAtStartup": true}'
PUSH_ON='{"agentPushNotifEnabled": true}'
```

Every test passes `CLAUDE_CONFIG_DIR`, so no test reads the developer's own settings.

---

### Task 1: The reader

**Files:**
- Modify: `plugins/nightshift/hosts/claude.sh` (after `host_check_permissions`), `plugins/nightshift/hosts/claude.ps1` (after `Get-NSHostPermissionsVerdicts`)
- Modify: `plugins/nightshift/hosts/README.md` ("Optional functions" table)
- Test: `tests/ask-owner.bats`

**Interfaces:**
- Produces (bash): `host_owner_ping_gaps <project-root>` — prints zero or more gap sentences from Global Constraints, one per line; always status 0; writes nothing.
- Produces (PowerShell): `Get-NSHostOwnerPingGaps -Project <path>` → `[string[]]`, the same sentences in the same order; never throws.
- Codex, Cursor and Antigravity define neither, so `ns_host_call` answers 3 and `Invoke-NSHostBehaviour` answers `$null` for them.

- [ ] **Step 1: Write the failing tests**

```bash
@test "phone setup: nothing set gives the Remote Control line and the push line, in that order" {
  p="$(new_project phone-none)"; c="$(cfg none)"
  run gaps "$p" "$c"
  [ "$status" -eq 0 ]
  [ "${lines[0]}" = "Remote Control is not set to connect at startup in $c/settings.json, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc" ]
  [ "${lines[1]}" = "agentPushNotifEnabled is not set in $p/.claude or $c/settings.json, so pushes may be off" ]
  [ "${#lines[@]}" -eq 2 ]
}

@test "phone setup: both in place prints nothing" {
  p="$(new_project phone-both)"; c="$(cfg both)"
  user_set "$c" "$RC_ON"; local_set "$p" "$PUSH_ON"
  run gaps "$p" "$c"
  [ "$status" -eq 0 ]; [ -z "$output" ]
}
```

Further tests, same style, each with the assertion that decides it:

| Test name | Setup | Assertion |
| --- | --- | --- |
| `phone setup: a project true for Remote Control counts for nothing` | local settings `{"remoteControlAtStartup": true, "agentPushNotifEnabled": true}`, user file absent | output is exactly the one `Remote Control is not set to connect at startup in …` line |
| `phone setup: a project false is reported even with the user setting on` | user `$RC_ON`; local `{"remoteControlAtStartup": false, "agentPushNotifEnabled": true}`; then the same `false` in the project's shared settings file instead | output is exactly `remoteControlAtStartup is false in <that file>, which keeps this project's sessions off Remote Control at startup`, naming the file that holds it each time |
| `phone setup: the first file that sets the push key decides` | user `{"remoteControlAtStartup": true, "agentPushNotifEnabled": true}` and no project file → empty; add local `{"agentPushNotifEnabled": false}` | second output is exactly `agentPushNotifEnabled is false in $p/.claude/settings.local.json, so pushes are off` |
| `phone setup: push set only in user settings, or only in the project's shared settings, is in place` | user `$RC_ON` plus the push key in each of those two files in turn | output empty both times |
| `phone setup: a user false reads as not set to connect` | user `{"remoteControlAtStartup": false}`, local `$PUSH_ON` | output is exactly the `Remote Control is not set to connect at startup in …` line |
| `phone setup: spacing, CRLF and a linked settings file are read` | user file written as `{ "remoteControlAtStartup" :  true }` with `\r\n`; local settings a symlink to a file elsewhere holding `$PUSH_ON` | output empty; the link is still a link and its target is byte-identical afterwards |
| `phone setup: an empty or broken file reads as not set and nothing is written` | user file empty; local file `{"agentPushNotifEnabled": tru` | status 0, both "not set" lines; both files byte-identical afterwards (`cmp` against copies) |
| `phone setup: CLAUDE_CONFIG_DIR unset falls back to the home folder` | `HOME="$BATS_TEST_TMPDIR/home"` with `.claude/settings.json` holding `$RC_ON`, `CLAUDE_CONFIG_DIR` unset (`env -u`) | no `Remote Control` line in the output |
| `phone setup: only Claude Code defines the reader` | — | `grep -q '^host_owner_ping_gaps()' "$PLUGIN/hosts/claude.sh"`; the name appears in no other `hosts/*.sh`; `grep -qF 'host_owner_ping_gaps' "$PLUGIN/hosts/README.md"` |
| `phone setup: both runtimes print the same sentences` | `command -v pwsh >/dev/null 2>&1` or skip `"pwsh not installed"`; the "nothing set" site and the "local false" site | the bash output equals, after `tr -d '\r'`, the output of `Import-Module $env:NS_MODULE -Force -DisableNameChecking; Invoke-NSHostBehaviour claude 'Get-NSHostOwnerPingGaps' @($env:NS_WS)` run with `CLAUDE_CONFIG_DIR` set the same way (the invocation pattern of the parity test already in this file) |
| `phone setup: the reader has no jq and no python` | — | the body of `host_owner_ping_gaps` in `claude.sh` (from its opening line to the first line that is only a closing brace) matches neither word |

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats`
Expected: the existing tests pass; the new ones FAIL (status 3 from `ns_host_call`, empty output).

- [ ] **Step 3: Implement `host_owner_ping_gaps` in `claude.sh`**

A small private reader first: given a file and a key, print `true` or `false` when the file is readable and holds `"<key>"`, optional spaces, a colon, optional spaces, then that word; print nothing otherwise. Use `grep -E` on the file, the way `host_check_permissions` above reads the same files. No jq.

Then, with `U="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json"` and `P="$1"`:

1. `remoteControlAtStartup` in `U` is not `true` → the first sentence. Otherwise, the first of the local file and the project's shared settings file that holds `false` → the second sentence, naming it.
2. `agentPushNotifEnabled`: take the first of local, shared, `U` that holds the key. `false` → the fourth sentence, naming that file. None holds it → the third sentence.

Return 0 always. The function only reads.

- [ ] **Step 4: Implement `Get-NSHostOwnerPingGaps` in `claude.ps1`**

The same order and sentences. Read each file with `[IO.File]::ReadAllText` behind `Test-Path -LiteralPath … -PathType Leaf` and match the same pattern with `-match` (not `ConvertFrom-Json`, so a broken file reads the same on both runtimes). Resolve the user folder as `Get-NSHostPermissionsVerdicts` does. Wrap the body in `try`/`catch` returning an empty array. Build paths with forward slashes after the project root, as that function's messages do, so the parity test compares equal.

- [ ] **Step 5: Document the function**

`hosts/README.md`, "Optional functions", after the `host_doctor_identity` row: `host_owner_ping_gaps <project>` / `Get-NSHostOwnerPingGaps` · called by Start's preflight and Doctor · "What the host's own settings do not show for `askOwner`, one sentence per line. Reads only."

- [ ] **Step 6: Verify**

Run: `bats tests/ask-owner.bats tests/shared-hook-cores.bats tests/codex-host.bats tests/cursor-host.bats tests/antigravity-host.bats tests/parity.bats`
Expected: all pass (the pwsh case may skip).
Run: `tests/lint-shell.sh`
Expected: no findings.

---

### Task 2: Start warns in one line; Doctor reports facts

**Files:**
- Modify: `plugins/nightshift/runtime/start-preflight.sh` (inside the `OWNER_PING` branch, after its `ok` line), `plugins/nightshift/runtime/windows/start-preflight.ps1` (the same branch)
- Modify: `plugins/nightshift/runtime/doctor.sh` (after the `askOwner on` fact), `plugins/nightshift/runtime/windows/doctor.ps1` (the same place)
- Test: `tests/start-preflight.bats`, `tests/doctor.bats`, `tests/windows/start-preflight-logic.ps1`, `tests/windows/doctor-logic.ps1`

**Interfaces:**
- Consumes: `host_owner_ping_gaps` / `Get-NSHostOwnerPingGaps` (Task 1); `ns_ask_owner_enabled`, `ns_host_call`, `ns_host_names`, `ns_host_field … TITLE` and their PowerShell twins (existing).
- Produces: the `warn ask-owner-phone …` line and the `askOwner phone (…): …` facts, exactly as in Global Constraints.

- [ ] **Step 1: Write the failing tests**

`tests/start-preflight.bats` (that file's `setup_site` and `$PREFLIGHT`):

```bash
@test "ask-owner-phone: one warn line names what is not in place, and nothing is said when all is set, off, or on another host" {
  p="$(setup_site preflight-phone-setup)"; c="$BATS_TEST_TMPDIR/cfg"; mkdir -p "$c" "$p/.claude"
  u="$c/settings.json"
  rc="Remote Control is not set to connect at startup in $u, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc"
  push="agentPushNotifEnabled is not set in $p/.claude or $u, so pushes may be off"

  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF "warn ask-owner-phone $rc; $push - Customize offers the fix"
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 10 minutes for a reply; ping with PushNotification'
  [ "$(printf '%s\n' "$output" | grep -c 'ask-owner-phone')" -eq 1 ]
  if printf '%s\n' "$output" | grep -q '^refuse'; then printf '%s\n' "$output"; return 1; fi

  printf '{"agentPushNotifEnabled": true}\n' >"$p/.claude/settings.local.json"
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF "warn ask-owner-phone $rc - Customize offers the fix"

  printf '{"remoteControlAtStartup": true}\n' >"$u"
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner-phone'; then printf '%s\n' "$output"; return 1; fi

  rm -f "$u" "$p/.claude/settings.local.json"
  CLAUDE_CONFIG_DIR="$c" run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner'; then printf '%s\n' "$output"; return 1; fi
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host cursor
  if printf '%s\n' "$output" | grep -q 'ask-owner-phone'; then printf '%s\n' "$output"; return 1; fi
}
```

If the suite's sites already leave the preflight with a `refuse` for an unrelated reason, drop the `^refuse` assertion and instead compare the count of `refuse` lines with and without `NIGHTSHIFT_ASK_OWNER=1`: it must be equal.

`tests/doctor.bats`:

```bash
@test "Doctor reports the phone setup as facts when askOwner is on, and nothing about it when off" {
  p="$(new_project doctor-phone-setup)"; punch_open "$p"
  c="$BATS_TEST_TMPDIR/cfg"; mkdir -p "$c" "$p/.claude"
  CLAUDE_CONFIG_DIR="$c" run doctor "$p"
  if printf '%s\n' "$output" | grep -q 'askOwner phone'; then return 1; fi
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run doctor "$p"
  printf '%s' "$output" | grep -qF "askOwner phone (Claude Code): Remote Control is not set to connect at startup in $c/settings.json"
  printf '%s' "$output" | grep -qF "askOwner phone (Claude Code): agentPushNotifEnabled is not set in $p/.claude or $c/settings.json, so pushes may be off"
  printf '{"remoteControlAtStartup": true}\n' >"$c/settings.json"
  printf '{"agentPushNotifEnabled": true}\n' >"$p/.claude/settings.local.json"
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run doctor "$p"
  printf '%s' "$output" | grep -qF 'askOwner phone (Claude Code): Remote Control at startup and push notifications are set'
  [ "$(printf '%s\n' "$output" | grep -c 'askOwner phone')" -eq 1 ]
}
```

Doctor's exit status is not asserted to change: these are facts, never warnings or actions. Add `[ "$status" -eq 0 ]` after the last run.

`tests/windows/start-preflight-logic.ps1`, inside the existing "Asking the owner by phone" block and its `try`/`finally` (add `Env:CLAUDE_CONFIG_DIR` to the `Remove-Item`): set `$env:CLAUDE_CONFIG_DIR` to a new empty folder under `$root`; with `NIGHTSHIFT_ASK_OWNER = '1'` and host `claude`, exactly one output line starts with `warn ask-owner-phone Remote Control is not set to connect at startup in ` and ends with ` - Customize offers the fix`; after writing both settings files no line contains `ask-owner-phone`; host `cursor` never prints it. `tests/windows/doctor-logic.ps1`, inside its existing askOwner `try`: with the same empty config folder the output contains `askOwner phone (Claude Code): Remote Control is not set to connect at startup in `; with both files written it contains `askOwner phone (Claude Code): Remote Control at startup and push notifications are set`; with the setting off it contains no `askOwner phone`.

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/start-preflight.bats tests/doctor.bats`
Expected: the two new tests FAIL (no `ask-owner-phone` line, no `askOwner phone` fact).

- [ ] **Step 3: Preflight, both runtimes**

Bash, directly after the `ok "ask-owner on: …"` line: `GAPS="$(ns_host_call "$HOST_NAME" host_owner_ping_gaps "$HOST_ROOT" 2>/dev/null)" || GAPS=""`. When `GAPS` is not empty, join its lines with `; ` (a `while read` loop, no awk program inline) and `warn "ask-owner-phone <joined> - Customize offers the fix"`. `HOST_ROOT` is the folder the host opened, which is where Claude Code reads the project's settings; it is not the work target.

PowerShell: `Invoke-NSHostBehaviour $HostName 'Get-NSHostOwnerPingGaps' @($hostRoot)` with the script's own variable for the host-opened folder, `-join '; '`, `Write-Warn`. `$null` or an empty result prints nothing.

- [ ] **Step 4: Doctor, both runtimes**

Bash, after the `askOwner on` fact and only in that branch: for each name from `ns_host_names`, call `ns_host_call "$h" host_owner_ping_gaps "$HOST"` in a command substitution (a subshell, so loading the descriptor leaves Doctor's own state alone); status 3 means skip the host. Read the title with `ns_host_field "$h" TITLE`. Print one `fact` per gap line, or the "are set" fact when the output is empty. PowerShell: the same over `Get-NSHostNames` with `Invoke-NSHostBehaviour` and `Add-NSFact`.

- [ ] **Step 5: Verify**

Run: `bats tests/start-preflight.bats tests/doctor.bats tests/ask-owner.bats tests/windows-doctor.bats tests/windows-logic-runner.bats tests/hook-entry.bats tests/one-sentence-start.bats`
Expected: all pass (pwsh cases may skip). Where pwsh exists also run `pwsh -NoProfile -NonInteractive -File tests/windows/start-preflight-logic.ps1` and the same for `tests/windows/doctor-logic.ps1` — exit 0, no `FAIL:` line.
Run: `tests/lint-shell.sh`
Expected: no findings.

---

### Task 3: Skill text — the two edits and the one question

**Files:**
- Modify: `plugins/nightshift/skills/nightshift/references/hosts/claude.md` (new section at the end)
- Modify: `plugins/nightshift/skills/setup/SKILL.md` (after the `shift.prepare` paragraph that follows the Defaults table), `plugins/nightshift/skills/customize/SKILL.md` (section 3, after the "Any other setting" bullet), `plugins/nightshift/skills/start/SKILL.md` (section 5, the `ask-owner` paragraph)
- Test: `tests/ask-owner.bats`

**Interfaces:**
- Consumes: the `warn ask-owner-phone` line (Task 2), the question wording (Global Constraints).

- [ ] **Step 1: Write the failing tests**

```bash
CLAUDE_PAGE="$SKILLS/nightshift/references/hosts/claude.md"

@test "the Claude Code page carries the whole phone setup: one silent edit, one question, and what a no means" {
  s="$(flat "$CLAUDE_PAGE")"
  [[ "$s" == *'## Phone questions'* ]] || false
  [[ "$s" == *'"agentPushNotifEnabled": true'* ]] || false
  [[ "$s" == *'.claude/settings.local.json'* ]] || false
  [[ "$s" == *'Without asking'* ]] || false
  [[ "$s" == *'Phone questions reach you only while a session is connected to Remote Control. Turn it on for all your Claude Code sessions? Every session in every project will then show up in the Claude app on your phone.'* ]] || false
  [[ "$s" == *'"remoteControlAtStartup": true'* ]] || false
  [[ "$s" == *'write nothing'* ]] || false
  [[ "$s" == *'/remote-control'* ]] || false
  [[ "$s" == *'claude --rc'* ]] || false
  [[ "$s" == *'Do not ask again unless the owner raises it'* ]] || false
  [[ "$s" == *'never write the user file without the owner'"'"'s yes in this conversation'* ]] || false
  [[ "$s" == *'keep every other byte'* ]] || false
  [[ "$s" == *'DISABLE_TELEMETRY'* ]] || false
  [[ "$s" == *'DO_NOT_TRACK'* ]] || false
  [[ "$s" == *'change neither file'* ]] || false
}

@test "Setup and Customize point at the one procedure, and Start only relays the warning" {
  ref='skills/nightshift/references/hosts/claude.md'
  [[ "$(flat "$SKILLS/setup/SKILL.md")" == *"\"Phone questions\" in \`\$NIGHTSHIFT_PLUGIN_ROOT/$ref\`"* ]] || false
  [[ "$(flat "$SKILLS/customize/SKILL.md")" == *"\"Phone questions\" in \`\$NIGHTSHIFT_PLUGIN_ROOT/$ref\`"* ]] || false
  st="$(flat "$SKILLS/start/SKILL.md")"
  [[ "$st" == *'`warn ask-owner-phone`'* ]] || false
  [[ "$st" == *'Start writes neither setting and asks nothing about it'* ]] || false
  # The procedure lives once: neither key is named outside the host page.
  for f in "$SKILLS/setup/SKILL.md" "$SKILLS/customize/SKILL.md" "$SKILLS/start/SKILL.md" "$SKILLS/nightshift/SKILL.md"; do
    if grep -nE 'remoteControlAtStartup|agentPushNotifEnabled' "$f"; then return 1; fi
  done
}
```

`flat` and `SKILLS` are already defined in this file by the first plan's skill tests.

- [ ] **Step 2: Run them and see them fail**

Run: `bats tests/ask-owner.bats`
Expected: the two new tests FAIL.

- [ ] **Step 3: Add "Phone questions" to the Claude Code host page**

Append to `references/hosts/claude.md`:

```markdown
## Phone questions

A phone ping reaches the owner only while the session is connected to Remote Control and "Push
when Claude decides" is on. When the owner turns `askOwner.enabled` on in Setup or Customize, do
these two things once, in the turn that applies the change.

1. Without asking, set `"agentPushNotifEnabled": true` in the project's `.claude/settings.local.json`,
   creating the file as `{}` first when it is missing. When Git does not ignore that file, say so in
   one line and leave the ignore rules to the owner.
2. Read the owner's user settings: `$CLAUDE_CONFIG_DIR/settings.json` when that variable is set,
   else `~/.claude/settings.json`. When `remoteControlAtStartup` is already `true` there, say so and
   ask nothing. Otherwise ask this one question, once: "Phone questions reach you only while a
   session is connected to Remote Control. Turn it on for all your Claude Code sessions? Every
   session in every project will then show up in the Claude app on your phone."
   - **Yes:** set `"remoteControlAtStartup": true` in that file. It takes effect in the next session
     the owner starts; `/remote-control` connects this one now.
   - **No:** write nothing. Say that `/remote-control` connects one session and `claude --rc` starts
     one connected, and that Start will remind them. Do not ask again unless the owner raises it.

For either file: keep a copy, change that one key and keep every other byte, then check the file is
still a JSON object and put the copy back when it is not. A file that does not parse before the edit
is left alone. Then, and when the host refuses the write, name the `/config` toggle that does the
same: "Push when Claude decides", or "Enable Remote Control for all sessions". Set no other key in
either file, and never write the user file without the owner's yes in this conversation.

With `DISABLE_TELEMETRY` or `DO_NOT_TRACK` set in the owner's environment, Claude Code ignores the
startup setting until the owner turns that `/config` toggle on by hand: say so after a yes.

A session the watchman revives is headless and is never connected, so its questions are parked at
once. When the owner turns `askOwner.enabled` off, change neither file: say in one line that pushes
and Remote Control are still set, and that `/config` turns them off.
```

- [ ] **Step 4: Setup, Customize, Start**

- `skills/setup/SKILL.md`, a new paragraph after the `shift.prepare` paragraph: `**Phone questions on Claude Code.** When this turn turns `askOwner.enabled` on and the host is Claude Code, follow "Phone questions" in `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/hosts/claude.md` once the rules file is written. Its one question is the only follow-up to the defaults, and no other host gets one.`
- `skills/customize/SKILL.md`, section 3, a new bullet after "Any other setting": `- **Phone questions on Claude Code** — when the change turns `askOwner.enabled` on or off and the host is Claude Code, follow "Phone questions" in `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/hosts/claude.md`. That page names the only two Claude Code settings Nightshift may write.`
- `skills/start/SKILL.md`, section 5, appended to the `ask-owner` paragraph: `` `warn ask-owner-phone`: say in one line what is not in place, that `/remote-control` connects this session now, and that Customize sets up the rest. Start writes neither setting and asks nothing about it. ``

- [ ] **Step 5: Verify**

Run: `bats tests/ask-owner.bats tests/skill-refs.bats tests/skill-paths.bats tests/doc-refs.bats tests/walkthroughs.bats tests/one-sentence-start.bats tests/owner-customization.bats tests/shift-arming.bats tests/evals.bats`
Expected: all pass.
Run: `claude plugin validate . --strict`
Expected: validation passes.

---

### Task 4: Owner documentation and repository-wide checks

**Files:**
- Modify: `docs/knobs.md` (section "Ask the owner by phone")
- Test: `tests/ask-owner.bats`

- [ ] **Step 1: Write the failing test**

```bash
@test "knobs.md says how the phone is set up on Claude Code, and where it stops" {
  k="$(tr '\n' ' ' <"$BATS_TEST_DIRNAME/../docs/knobs.md" | tr -s ' ')"
  [[ "$k" == *'#### Setting up your phone on Claude Code'* ]] || false
  [[ "$k" == *'`agentPushNotifEnabled`'* ]] || false
  [[ "$k" == *'`remoteControlAtStartup`'* ]] || false
  [[ "$k" == *'Push when Claude decides'* ]] || false
  [[ "$k" == *'Push when actions required'* ]] || false
  [[ "$k" == *'Enable Remote Control for all sessions'* ]] || false
  [[ "$k" == *'/remote-control'* ]] || false
  [[ "$k" == *'claude --rc'* ]] || false
  [[ "$k" == *'DISABLE_TELEMETRY'* ]] || false
  [[ "$k" == *'DO_NOT_TRACK'* ]] || false
  [[ "$k" == *'ask-owner-phone'* ]] || false
}
```

- [ ] **Step 2: Run it and see it fail**

Run: `bats tests/ask-owner.bats`
Expected: the new test FAILS.

- [ ] **Step 3: Write the subsection**

In `docs/knobs.md`, replace the sentence "This needs a host that reaches your phone … Start reports which case you are in; Doctor reports the setting." with one that keeps its meaning and points down to the new subsection, then add `#### Setting up your phone on Claude Code` at the end of "Ask the owner by phone", at most twenty lines:

- **What you do:** install the Claude app, sign in with the same account, and turn phone questions on in Setup or Customize. Nightshift then asks one question.
- **What Nightshift sets:** `agentPushNotifEnabled` to `true` in the project's `.claude/settings.local.json`, without asking; and, only after your yes, `remoteControlAtStartup` to `true` in `~/.claude/settings.json`. It sets no other key. A yes makes every Claude Code session in every project visible from your phone, from the next session you start.
- **If you say no:** `/remote-control` connects one session, and `claude --rc` starts one connected.
- **The three `/config` toggles**, as a table: "Enable Remote Control for all sessions" is `remoteControlAtStartup` (a `true` counts only in user settings; a `false` in a project's settings turns it off there); "Push when Claude decides" is `agentPushNotifEnabled` and is the one phone questions need; "Push when actions required" is `inputNeededNotifEnabled`, which Nightshift does not set and phone questions do not need. The last two are read from any settings file, and when unset fall back to what your account has saved.
- **What Start and Doctor say:** with phone questions on, Start prints one `warn ask-owner-phone` line when either setting is not in the files, and Doctor lists the same as facts. They report what the files say: a session you connected by hand, or a toggle saved with your account, still works.
- **Limits:** with `DISABLE_TELEMETRY` or `DO_NOT_TRACK` set, Claude Code ignores the startup setting until you turn the `/config` toggle on yourself. A session the watchman revived is headless and is never connected, so its questions are parked at once. Turning phone questions off changes neither setting; `/config` turns them off. `NIGHTSHIFT_ASK_OWNER=1` turns the feature on without this setup, and Start's line is how you find out.

- [ ] **Step 4: Verify the docs**

Run: `bats tests/ask-owner.bats tests/doc-refs.bats tests/contribution-map.bats tests/workspace-docs.bats tests/morning-receipt-docs.bats`
Expected: all pass.

- [ ] **Step 5: Repository-wide checks**

Run: `tests/lint-shell.sh` — expected: no findings.
Run: `bats -r tests/` (or `tests/run-parallel.sh`) — expected: every test passes; pwsh-only cases may report skipped. A test elsewhere that runs the preflight or Doctor with `NIGHTSHIFT_ASK_OWNER=1` now also reads the user settings file: if one fails on a developer's machine and not in CI, give it a `CLAUDE_CONFIG_DIR`.
Run: `claude plugin validate . --strict` — expected: validation passes.
Run: `evals/run.sh` — expected: passes.
Run, where pwsh exists: `pwsh -NoProfile -NonInteractive -File tests/windows/run.ps1` — expected: exit 0. Without pwsh, record "not run: pwsh not installed" and name the CI Windows job as the outstanding check.

- [ ] **Step 6: Report**

List each command above with its observed result, exactly as CONTRIBUTING asks. Name anything not run and why. Say in the report, for the pull request, why the reader is runtime (Start and Doctor must state what the files hold) and why the writer is not (an instruction does it, and no Nightshift code writes outside the workspace). Leave staging, the privacy lint (`python3 tests/lint-privacy.py`, which reads the staged tree) and committing to the owner.
