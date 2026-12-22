---
name: setup
description: Scaffold .nightshift/ and propose quality gates for this stack in at most four questions, with every default on one screen; asks, never imposes.
license: MIT
metadata:
  internal: true
---

Set up Nightshift in this project in at most four questions. Scaffold first, then ask the
questions in section 3, apply every answer in the same turn, then print the summary in section 7.

The four state files and what each holds are in
`$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/shift/state-map.md`. Known later work is a draft (`ns draft new`), never an order for Hunt or a parked decision.

Resolve `$NIGHTSHIFT_PLUGIN_ROOT` to the copy this host installed, as an absolute path:
`${CLAUDE_PLUGIN_ROOT}` on Claude Code, `${CURSOR_PLUGIN_ROOT}` on Cursor, `$PLUGIN_ROOT` on Codex when
set, otherwise the plugin folder this skill was loaded from, which holds `skills/setup/SKILL.md`. A copy
another host installed is the wrong runtime. Run every command below through
`"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns"`; on native Windows that is
`& "$NIGHTSHIFT_PLUGIN_ROOT\runtime\windows\ns.ps1"` in the PowerShell tool, with the same verbs. It finds the
host and the workspace. `ns help` lists the verbs, `ns <verb> --help` explains one, and `ns bind` prints
the workspace and `$NS`, its `.nightshift/` folder. `$SHIFT` below is the folder of the shift in hand,
`$NS/shifts/<name>/`. Set `NIGHTSHIFT_SHIFT=<name>` on a command to say which shift it means (native
Windows: `$env:NIGHTSHIFT_SHIFT`), and `ns path <key>` prints where a file is (`ns path --list` names
every key). The working directory persists between calls, so never use a bare relative path.

When the core this copy runs is not installed, `ns` says so and names the plugin's README: relay its
lines to the user and stop; the user installs the core as the README says, then runs setup again.

If the user explicitly identifies a different existing workspace containing `.nightshift/`, show
both absolute paths and ask for confirmation. On yes, run
`"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" link-workspace --host-root "$TASK_ROOT" --workspace "$PROPOSED_WORKSPACE"`.
The pointer is local-only and state remains in the authoritative workspace; never copy it.

## 0. Reject disposable ChatGPT scratch workspaces

Before creating or changing any file, resolve the project root to an absolute path. If it is under
`/workspace/scratch/`, this is a disposable ChatGPT scratch workspace that cannot affect the user's
repository. **Stop immediately: create no `$NS/` directory, rules, settings, receipts repo,
or other files.** Tell the user directly:

> Nightshift needs a persistent software project workspace. This ChatGPT conversation is using a
> temporary workspace, so files created here will not affect your repository.
>
> Open your project in Codex (a Git repository or a persistent local folder), or start Codex connected to its GitHub repository. Then mention
> Nightshift and say: “Set up Nightshift in this project.”

Leave Claude Code out of this ChatGPT-specific redirect: the user is already in an OpenAI
product, so give them the shortest OpenAI-native route. Do not infer “temporary” merely because the
project is not a git repository — local non-git projects and the recommended parent-workspace
layout remain valid. Only a path under `/workspace/scratch/` stops Setup, never another folder whose name
or place looks temporary.

Detect the work mode and the work target. When the choice is ambiguous (several child repositories,
or a folder that could be either mode), explain it and ask before persisting it; that is section
3's first question. An obvious single repository is not asked: it is stated in the summary.
`ns work-mode` prints the mode to offer:

- `repository` — the folder is a Git repository, or exactly one immediate non-hidden child is. Record it
  with `ns work-target --path <that repository> --mode repository`.
- `workspace` — the folder is no repository and holds several independent ones, which it lists as
  `repository=<name> <path>` lines. One shift can then work across them. Show the list, ask which ones the
  shifts work on, and record exactly those:
  `ns work-target --mode workspace --repository <path> --repository <path>`. Notes folders and the
  repositories the owner leaves out stay outside every shift. An owner who wants one repository alone gets
  repository mode.
- `artifact` — there is no Git repository. The persistent folder itself is the work target
  (research, docs, audits, planning): `ns work-target --path <folder> --mode artifact`. Say so plainly:
  gates, commits, and stack detection that require Git do not apply; an item completes with its receipt.
- scratch (`ns work-mode` exits 2) — stop; create nothing.

Never persist an ambiguous mode until the owner confirms. Never `git init` a notes folder to change an artifact proposal into repository mode.
On a later Setup, keep the recorded mode and targets unless the owner explicitly changes them; running
`ns work-target` again replaces the choice.

## 1. Scaffold `$NS/` (never clobber an existing shift)

**State version.** For an existing site, use the runtime's `ns migrate-state` preview to identify
the workspace layout and the current version. If the runtime reports a newer or malformed marker, show its diagnostic and
stop. Never rewrite or downgrade the marker by hand.

When the preview reports an older supported layout, offer migration on the defaults screen. Show
what will move, what links will change, and any conflicts. Run `ns migrate-state --apply` only
after an explicit yes and only when the preview permits it. A refusal to migrate an armed site or
a conflict leaves the existing layout in place. A new site's scaffold writes the current marker.

```bash
"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" scaffold
```

It writes the drafting table, and what is missing in the project's only shift when there is one, and
reports `wrote <path>` or `kept <path>`, so a name the owner already has is left exactly as it is and
running it again is a safe repair. It makes no shift folder: Start makes one when a plan starts, and Hunt
when it has work for one. It also records this project once on the person's project list.
Read its output back. The work orders and the product notebook wait until something needs them: Hunt runs
`ns scaffold work-orders` when it stages an order, and cutting a product-evolution item runs
`ns scaffold product`. The copies carry resolved absolute paths — a person pasting a command out of
their own punch list has no `$NS` — and the shipped templates are unchanged. Never write those
tokens into `rules.json`: revival and clock-out text stay owner-editable, and the gate qualifies
bare `.nightshift/` mentions at injection time.

## 2. Where the site lives, and what Git sees

For a new setup, recommend the site at `<repo>/.nightshift/`, beside the code it plans, and let the
owner choose another folder instead: a parent folder outside every repository keeps the site
private to the owner's own computer. An existing site is reused where it is; never move one.

Whether the team shares its project records through Git is a line on the defaults screen
(section 3). With sharing, run `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" scaffold shared`: it writes
the shipped `$NS/.gitignore` and `$NS/.gitattributes` and keeps either file the site already has.
They let Git see
the plans, decisions, rules, receipts and filed shifts, and keep private what belongs to each
person: raw evidence, private messages, STOP, leases, watchman files and the runtime's own folders.
They are the owner's files from then on; Nightshift reads what Git sees. Take out a `.nightshift/`
line Setup wrote to the repository's `.gitignore`. The owner chooses when to stage, commit and
push; Setup does neither.

When raw data of filed shifts is committed already, in the project's repository or the receipts
repository, `ns doctor` says so in one line with the command that stops tracking it. Tell the owner that
the files stay on disk and that what was committed stays in Git's history, and leave the command to them.
Never rewrite history.

When the owner wants to share more or less than that, keep a personal room outside the repository,
or take in shared rules, plans or catalogs a pull changed, read
`$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/setup/sharing.md`. Show the preview first, and apply only on the
owner's yes.

Without sharing (the shipped default), keep Nightshift's state out of git. If `$NIGHTSHIFT_WORKSPACE` is
itself a git repo, append a line `.nightshift/` to `$NIGHTSHIFT_WORKSPACE/.gitignore` (create the
file if needed; do not duplicate the line). If it is not one, `.nightshift/` is already outside
every repo, so write no `.gitignore` there. The history of shifts is then the owner's alone.

Copy `$NIGHTSHIFT_PLUGIN_ROOT/config/nightshift-rules-template.json` to
`$NS/rules.json` as-is if it does not already exist, so section 3 shows real values (section 5
covers the file).

## 3. The questions — at most four

Ask these in this order and nothing else. Skip any whose answer is already clear. Never split one
into several turns.

1. **Work target** — only when it is ambiguous, as above.
2. **Gates** — the detected proposal, answered with accept, edit or none (below).
3. **Defaults** — every remaining choice on one screen (below), answered once.
4. **Copy-in files** — only when the owner chose a shift worktree: which ignored files the tests
   need, such as `.env.test`. List only those in `shift.copyIn`; never propose `.env` itself.

A rerun asks the same questions with the owner's current values in place of the defaults, and
changes only what the owner names.

### Gates

Detect the stack in the persisted work target from
`ns catalog-index --catalog gates` and
`$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/compose/gates-catalog.md`
(monorepo-aware). Read only the stacks whose Detect matches, in the order the index prints them.
A key is a path: under a stack that matches, take the deepest stack that matches too, and the
stack above it otherwise.
An owner's stack of the same key replaces the shipped one; say where each proposal came from.
A plugin or marketplace manifest may sit at the work-target
root or one directory down at `plugins/<name>/.claude-plugin/` /
`plugins/<name>/.codex-plugin/`; that nested layout is a match when no
language-stack row already won. Show the detected proposal with three first-class answers:

- **accept** the proposal as-is,
- **edit** it — add, remove, or replace with THEIR own commands (any shell command is a valid gate),
- **none** — no workspace gates.

Explain that every plan starts from these commands. The shipped `fast` profile skips
that block. The defaults screen is where the owner selects when the gates run. An item can still
have its own `Verify:` checks.

Artifact mode has no stack to detect: skip this question.

### Defaults

One list, each line with its value and one line of meaning. The owner answers **accept all**, or
names what to change in the same reply ("worktree yes, 6 hours, deny sudo"). Apply the changes in
that turn; do not ask a second round.

| Line | Shipped value | Meaning |
| --- | --- | --- |
| Share through Git | no; with the site inside the repository, offer yes | the team sees the plans, decisions, rules, receipts and filed shifts through Git, under the shipped `.nightshift/.gitignore` the owner can edit; `ns share` changes it by category or path, with a preview first |
| Receipts repo | no | a local-only git repo inside `$NS/`, so every punch-list change has history; never pushed, never touches the project's history. Not offered when sharing through Git: the project's Git cannot see into a repository inside `.nightshift/` |
| Shift worktree | no | a shift composed in a conversation also works in its own git worktree and branch, as one started from a plan always does, so the owner's checkout and uncommitted edits stay untouched; show the proposed `shift.prepare` command beside it |
| Remove merged Builder worktrees | yes | a Builder's worktree goes by itself once its item is ticked, its work reviewed, merged and checked, and nobody uses it; branches, commits, receipts and votes stay, and so does a worktree that holds anything not committed |
| Site inspection | hourly | the heavier batch (coverage, dead code, Sonar) every N items or H hours; only when gates were accepted or edited |
| Verification profile | `fast` | `fast`, `balanced`, `strict`, or `custom`: when the `## Gates` commands run |
| Typical hours | none | the hours a composed shift gets when the owner names none |
| Execution | `run-direct` | a composed shift starts at once; `review-first` shows it for approval first |
| Tooling policy | `auto-add` | `auto-add` adds standard development tools the project selects; `review-missing` or `existing-tools` hold back |
| Recovery | `host-default` | a session that died or stalled is revived, and a finished one clocked out, under the host's own permissions; `inherit-recorded-scope` restores a recorded Codex sandbox only |
| Phone questions | off | when on (`askOwner.enabled`), a shift pings the owner's phone for a significant owner decision, keeps working, and applies its default after `askOwner.waitMinutes` (10) with no reply; it needs a host that reaches the phone and carries the reply back, which today is Claude Code with Remote Control connected |
| Elevation | all allowed | `sudo`, containers, global packages, daemons, external logins; name any to deny |
| Evidence | check `off`, review `off` | whether a missing evidence file blocks a tick, what happens when it cannot be produced, and whether the agent reviews its own evidence |

The proposed `shift.prepare` command comes from the work target's lockfile and installs its
dependencies without changing it (`pnpm-lock.yaml` → `pnpm install --frozen-lockfile`,
`package-lock.json` → `npm ci`, `yarn.lock` → `yarn install --immutable`, `uv.lock` → `uv sync`,
`poetry.lock` → `poetry install`, `Gemfile.lock` → `bundle install`, `Cargo.lock` → nothing).

**Phone questions on Claude Code.** When the host is Claude Code and this turn turns
`askOwner.enabled` on, or the owner asks to set up phone questions, or Start printed
`warn ask-owner-phone`, follow "Phone questions" in `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/hosts/claude.md`
once the rules file is written. Its one question is the only follow-up to the defaults, and no other
host gets one.

Present the receipts repo neutrally: never describe the repo as recommended; the default is no.

**Artifact mode** shows only the lines valid there: receipts repo, typical hours, execution,
recovery and evidence. It persists `fast` and existing-tools without showing them: a notes folder
has no repository toolchain to add, and repository-tool policies (`auto-add` and
`review-missing`) are invalid there.

**What this version also offers goes on the same screen**, one line each, never a separate question:

- a state move, when the runtime reports an older supported layout (section 1): the
  `ns migrate-state` preview, applied only after an explicit yes;
- keys this version added to the rules template that the owner's file lacks (section 5);
- a contract restore, when the owner's punch-list contract differs from the shipped one (section 5);
- the shipped rule profiles, any one of which may replace the screen's values (section 5).

## 4. Applying the answers

- **Receipts repo** — on yes: if `$NS/.git` does not exist, run `git -C "$NS" init` rather than
 `cd`-ing there. The run state is then versioned in its own local-only git repo.
 Then run `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" scaffold receipts-repo`: it writes the shipped list of what
 this repository leaves out into `$NS/.gitignore`, the runtime's own files and the raw data of live and filed
 shifts, and adds only what is missing to a file that is there.
 Make one initial commit only when setup created the receipts repository.
 Creating the repo does **not** turn on headless auto-commit — that is `receiptsAutoCommit`
 in `rules.json`, shipped `false`; the owner commits the receipts tree when they want.
 **Never add a remote to it, never push it.**
- **Shift worktree** — on yes set `shift.isolation` to `worktree`, `shift.prepare` to the proposed
 command (or the owner's), and `shift.copyIn` to question 4's answer, in `$NS/rules.json`.
- **Remove merged Builder worktrees** — on no set `shift.autoRemoveMergedWorktrees` to `false` in
 `$NS/rules.json`.
- **Gates** — a plan and Hunt write the `## Gates` block of their own punch list from the gates
 catalog, so commands accepted as proposed need no file. Save edited ones, and a site-inspection
 interval that is not hourly, as this project's own stack of the same key,
 `$NS/catalogs/gates/<key>.md`, as "Adding a stack" in the gates catalog says: every later plan finds it.
 When the project's shift already has a punch list (`ns path punch-list`), write the commands and the
 interval into its `## Gates` block too, replacing the placeholder. In a workspace of
 several repositories, a check of one of them is a line `- <repository>: ` with its command in backticks,
 and runs when an item changed that repository. On none, write nothing.
 The block is plain markdown the owner may edit anytime; run Setup again
 (`/nightshift:setup` on Claude Code, or ask Nightshift to set up on Codex) to re-detect after a
 stack change. The contract's immutability binds the agent, not the owner.
- **Verification profile, hours, execution, tooling** — persist with
 `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" shift-policy defaults-set --verificationProfile <name> --hours <n|null> --toolingPolicy <name> --execution review-first|run-direct`.
 It writes the `shift` block of `$NS/rules.json` — the one file the owner edits — and
 reports what it stored; never put the answer in the punch list. It only prefills what Hunt and
 Quality compose with; either skill may change it for a single shift.
- **Recovery, elevation, evidence** — write only the keys the owner changed
 (`recovery.launchScope`, `elevation.<category>.policy`, `receipts.evidence.check`,
 `receipts.evidence.unavailable`, `receipts.evidence.review`) into `$NS/rules.json`, keeping every
 other value byte for byte.
- **State move, template keys, contract, profile** — apply each only on the owner's explicit yes,
 as section 1 and section 5 describe.

## 5. Permissions — configured by the owner

An unattended shift cannot answer permission prompts. Say once that the owner configures
permissions directly in the host before starting unattended work; this is a statement, not a
question. Never write permission modes,
allowlists, or approval settings, and never enable permission bypass on the owner's behalf.
Beyond what the host permits, Nightshift adds only the restrictions the owner sets.

Recovery uses `recovery.launchScope` in `$NS/rules.json`. The shipped `host-default` adds no
permission arguments and uses the owner's independently configured host permissions; it does not
promise the same scope as the original session. `inherit-recorded-scope` restores a recorded
restricted Codex sandbox when supported; missing or unsupported scopes refuse recovery. The legacy
`host-grant` value is refused. Never change the active session's permissions. If the owner keeps
interactive approvals, say that a prompt or denial can leave unattended work needing their
attention.

## 6. The rules file — every knob in one place

`$NS/rules.json` is the owner's one config file, defaults inline. It lives in nightshift's own
folder on purpose: everything nightshift is in one place, kept out of repo history by the same
`.nightshift/` gitignore, versioned by the receipts repo when one exists — and deleting `$NS/`
removes all of nightshift, rules included. `ns doctor` names a rules file that is not a JSON
object; report a broken one plainly — never half-apply it.

The template's `$schema` field points at
`$NIGHTSHIFT_PLUGIN_ROOT/config/nightshift-rules.schema.json` so editors
catch invalid names, types, and values; it is ignored at runtime. Editor discovery is documented
in https://github.com/orwa-mahmoud/nightshift/blob/main/docs/knobs.md.

The rules file is portable across hosts, so never generate a host-specific copy. Its `toolDeny`
map carries three native question names: `AskUserQuestion` for Claude Code, `request_user_input`
for Codex, and `AskQuestion` for Cursor. A non-empty value denies that exact tool with the owner's
message; an empty value allows it. All three entries stay present so deleting a key can never
activate an invisible default. JSON has no comments; the schema descriptions and
https://github.com/orwa-mahmoud/nightshift/blob/main/docs/knobs.md#tool-rules are the inline help.

The hooks read this file directly on every tool call: an owner's edit applies from their very next
action. Nothing is synced anywhere, nothing needs a restart, and there is no second copy. Env vars
of the matching names (`NIGHTSHIFT_FORBIDDEN_COMMANDS`, `NIGHTSHIFT_TOOL_RULES`, …) remain
session-start overrides for tests and one-off exceptions — say so only if asked. If Claude Code's local
project settings still carry `NIGHTSHIFT_*` env keys an earlier version
synced from this file, offer to remove them on the defaults screen: the file is the one copy.

**On a site that already has its rules file,** or when the owner names a rule profile, read
`$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/setup/rerun.md` before showing the defaults screen: it says how to
offer the shipped profiles, the keys this version added and the template's contract. Offer them,
never impose them; a value or wording the owner already has is never touched, and nothing is
applied without an explicit yes.

## 7. Summarize

Print where `.nightshift/` is, the work target or the chosen repositories, what was scaffolded, whether a receipts
repo was created, the gates that were written (or that none were), and the defaults now in
`$NS/rules.json`. Close that summary with the one sentence that starts a shift, for example:
say *"improve this project for 5 hours"*. Hunt composes it from the catalog and starts.
Hand-written work goes in as a draft (`ns draft new`, or a line typed in
`$NS/staging/drafting-table.md`), joins a plan, and starts with `/nightshift:start` on Claude Code, or by asking Nightshift to start on Codex. Name
`/nightshift:customize` for every other setting; editing `$NS/rules.json` by hand or asking in
plain words works the same. The open-ended product-evolution shift keeps its evidence and ranked
work in `$NS/product/product-research.md` and `$NS/product/opportunity-map.md`, written the first
time such an item is cut.

## 8. How the person uses Nightshift — asked once

This is about the person, not the project, so it is not one of the four questions and it is asked
once for all their projects. Run `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" experience`. Only
`experience unset` is a reason to ask: after the summary, offer the three choices in one message
and record the answer with `ns experience app`, `ns experience plugin` or `ns experience later`.

- **The app** — the full interactive experience beside the plugin: the same records on screens,
  with chat, plans, review and health. Nothing is installed or started without the person's yes.
  The core this plugin runs already carries the app and fetches its screens the first time. On a yes, open
  it as the Open skill says. Mention Node.js only when the person asks to install through npm.
- **The plugin only** — everything still works through the agent, in this conversation.
- **Decide later** — record `later` and do not raise it again.

With the same question, on Claude Code, say in one line that Claude Code updates a plugin by itself
only when the person turns auto-update on: `/plugin`, then Marketplaces, then Nightshift's. Never
change it for them.

Whatever is chosen, receipts stay plain Markdown in the project and read the same everywhere. The
person changes the choice at any time with `ns experience <choice>`; a Setup run again, or Doctor,
does it when they ask, and never asks on its own once a choice is on record.

When the choice on record is `app`, end the reply with this one line (`$nightshift:open` on Codex), and
mention the app nowhere else:

The same records open in the app: `/nightshift:open`.
