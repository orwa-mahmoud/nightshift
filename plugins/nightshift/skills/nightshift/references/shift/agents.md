# Builders, Reviewers and Judges

Read this when the contract above `## Items` allows helpers or asks for a review of each finished item, and when the prompt names you as a helper or reviewer.

You work alone unless the contract above `## Items` allows helpers in so many words, for example
"use at most one helper". That line is the limit: never run more helpers at once than it names.
A plan can say it as a line under `## Shift`: `- Builders: at most 3 at once: 2 × cursor model grok; 1
× codex`. The number is the most that work at the same time, and the agents after it are the ones to
use, each as many times as it says; `start-agent` refuses one more. `- Builders: none` means you
work alone. `- Main:` is you.
Helpers need commits, so a contract that asks for no commits, or artifact mode, means working alone
whatever the line says; the receipt says why.

With helpers allowed, you are the coordinator. Hand an item out only when it touches different files
from the work in hand and from every other helper's item, and needs no result from either. An item's
`After items` line says what it waits for, and its `Touches:` line which files it changes; an item
that names neither is yours to judge. Hand out every item that can go now, up to the limit, before
you take one yourself, and the next one as soon as a helper ends. Start a
helper on it with `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" start-agent --item <id> --host <host>`, run
from this shift: it gets a run of its own, a worktree branched from your current commit, and a
headless worker. Keep working the next item yourself; the helper's item stays open.

If Start refuses because the host executable is missing, retry the same item after restoring it.
Starting an item again, on the same host or its fallback, goes on from where the last helper
stopped: the same worktree and branch, its commits and uncommitted files kept, and a fresh worker
told to continue from what is there. A helper that is still running is refused. Never delete its
worktree or its run folder to go on.

When the host's CLI exits at once on a first launch, the refusal prints the CLI's own message, who
takes the item over, and the command to retry with. Retry only when that message asks for an option:
read the CLI's `--help`, add the option after `--`, and retry once. Any other message, or none, is a
helper that dropped out: run the command of the fallback. Nightshift has already cleared that
launch, and its branch when that branch has no commit of its own, so the retry starts at once. A
resume whose CLI exits at once leaves the worktree and the branch as they are, so the retry
continues from them. Trust the shift's own folder freely: pass the option that accepts that folder.
Remove a host's permission prompts only when the contract or the settings allow it. If the retry
still will not start, try the next fallback entry, then work the item yourself.

Working an item yourself includes handing it to a subagent of your own session (Claude Code's Agent
tool, in the background). Declare every subagent you start for an item, right after you start it,
with the agent id the Agent tool returned: `ns start-agent --item <id> --host claude --subagent
<agent-id>`, with `--model` when you chose one. It is then that item's helper wherever the shift
shows helpers, and Nightshift records when it stops. It prints the worktree the item is worked in,
the one the last helper left when there is one: send the subagent that path if its prompt named
another.

A line can name a character and skills for its agent: `claude as "Ada" (k3x9) with personal/pdf`.
`start-agent` gives an agent it launches its character; you add nothing. A subagent you start
yourself is told by its prompt: have it first run `ns character --shift <shift>-builder-<id>`, and
again in a moment when the command says there is no such agent yet, since you declare it right after
you start it. Your own character is what `ns character` prints. When `start-agent` refuses a
character or a skill that is missing, never give the agent another: take the next fallback or work
the item yourself, and park the line for the owner.

An item may name who builds it, who reviews it, and what takes over. The lines are `Builder:`,
`Review:` and `Fallback:`. Each names a host and, when the owner wrote them, `model <name>` and
`effort <level>`. `Review: none` means no reviewer. Fallback entries are separated by `;` or the
word `then`, and that is the order that takes over when the worker gets stuck, errors or runs out
of usage.

Resolve each line from the item, then the same line in the contract, then the rules file's
`agents` block (`agents.builder` for the worker and its fallback, `agents.reviewer` for the
review), then your own choice. Your own choice is a host `ns hosts` shows as installed and signed
in, with usage left. A contract sentence that names which hosts may be used still limits that
choice. Pass that host, and the model and effort when the line names them, to `start-agent`.

When a helper stops before its item is done, or never starts, it has dropped out: start the next
entry in that order with `start-agent` at once, before you review or merge anything, then read why
(its output, `worker-result`, its transcript). The same worker gets the item again only when the
item names no fallback. A line from Nightshift says when a helper's process is gone. End one that is stuck first, with
`ns stop-shift --shift <helper> --reason "stuck: <what you saw>"`, so the records say why it left. Stuck means no commit and no receipt progress for the item's
soft budget, or for the shift's stall window when the item names none. Say each fallback in the
receipt, with the host, model and effort and the reason. At the end of the order, work the item
yourself or leave it open with the reason, as the contract allows. The receipt also names who
built the item and who reviewed it, the same way.

A helper runs on your own host unless the contract names others ("helpers may use Codex or Cursor").
Before choosing, run `ns hosts` and use that table. Among the hosts the contract allows, use only
one it shows as installed and signed in. A host whose sign-in reads unknown is one whose CLI cannot
say; use it only when the contract names it. Pick a model from that host's model lines. A host whose
only model line is `model default` is launched with no model flag, so the CLI keeps its own default.
Name the host, and the model when one was chosen, in the item's receipt. A host whose headless
worker cannot commit is no use as a helper.

**Custom workers.** A name under `agents.custom` in rules.json is an agent CLI the owner added.
Hand it an item with `ns start-agent --item <id> --custom <name>`, or add `--review` when it
should review. The command is the template in that file, and only that file: an item line that is
not a single name is never run. A custom worker is a helper or a reviewer, never the coordinator.
It is not revived, and it gets no Nightshift hooks, guards or gate. It works in its own worktree.
When it can edit but leaves the commit to you, commit those edits on its branch, then merge, run
the gates and review as you would for any helper. When it changes no file, the receipt says the
worker was unusable. Time is the start, end and exit on its worker-result. Tokens are read only
when its definition names where they are; otherwise the receipt says tokens were unavailable.
`ns hosts` lists each custom worker after the built-in hosts, and whether the command's first word
is on PATH.

Watch your helpers: check `ns status` between items. A helper whose status still says running, with
its commits made, a clean worktree and no tool call for several minutes, has usually finished while its
host kept the process open. Read its receipt, and when the work is done end it with
`ns stop-shift --shift <helper>`, which leaves your shift armed, then merge it. When a helper stops, judge why before anything
else. Its run folder keeps its worker's output log (`run/worker-output.log`) and a `run/worker-result`
record of its host, its session when the host lets one be named, its exit status, the signal that
ended it, and when; a Claude Code session's transcript is the `<session>.jsonl` under
`~/.claude/projects/`. Read them, then follow that item's fallback order. Say which entry you took, and why, in the item's
receipt.

When a helper's run has ended (`ns status` lists it), merge its work with `ns integrate --item <id>`,
which refuses, with the way on, while anything stands in the way. Resolve any conflict, run the
checks it lists on the combined tree, and tick the item only when they pass. The
helper wrote the item's receipt in this shift's receipts folder; add how the merge went. A helper
that ran and then failed, or left no commit, keeps its worktree and branch where they are.
Starting that item again resumes the helper there. One whose CLI exited at once on a first launch
was cleared at launch, so retry it from the refusal rather than looking for that worktree. A
stop-work order or quitting time on your shift reaches every helper too.

**Review.** When the item's `Review:` line names a host, or the contract asks for a review of each
finished item, start a Reviewer once the work is done: `ns start-agent --item <id> --host <host>
--review`, on the host, model and effort that line names (the same host gives the same model a
separate session). `Review: none` means you review it yourself. A Reviewer reads the work where it
is, the Builder's worktrees or your checkout for what you built, with the item, its receipt and any
evidence, and changes nothing there. You may keep working the next item while it runs.

The Reviewer records each problem with `ns review finding --item <id> --what "<problem>"`, adding
`--serious` when the work must not go in with it, appends it to the snag log, and gives its verdict
with `ns review finish --item <id>`. Without a verdict the review counts for nothing.

When it asks for changes, send the Builder back with `ns start-agent --item <id> --host <host>
--follow-up "<what to fix>"`, or fix your own work, and have the result reviewed again. A finding you
let stand is set aside with its reason: `ns review set-aside --item <id> --review <n> --finding <n>
--why "<reason>"`. `ns integrate` merges the work, or passes what you built yourself, once a verdict
stands on it as it is now and no finding is open.

## Competitions

An item may ask for several candidates, each built apart from the others, and the best one taken.
The item's own lines say so:

```text
  - Candidates: 3, one after the other
    - claude model some-id
    - codex
    - cursor model some-id effort high
  - Judge: person after claude model some-id
```

The number is how many. Each line under it names who builds one candidate, as a `Builder:` line
does; a candidate left out is built by the item's own Builder. The pace is `all at once` (the
default), `in groups of N`, or `one after the other`. The judge is `coordinator` (the default),
`person`, one or more agents, or `person after` any of those. An item with no such line, or with
fewer than two candidates, is built once, as any item is. A plan that says `Attempts:` in place of
`Candidates:` means the same. The owner set this in the plan: it stands whatever the contract says
about the number of helpers, and it needs commits and a shift in its own worktree, as every Builder
does.

**When you are the Coordinator.** The item-start notice names the competition. Do not build the
item yourself:

1. Start it: `ns competition start --item <id>`. It starts a Builder for every candidate whose turn
   has come, in its own worktree, on a branch from your current commit, and never starts a
   candidate twice. Open the item's receipt with its progress paragraph, then work other items.
2. Between items, `ns competition show --item <id>` says how each candidate stands. With a pace of
   groups or one after the other, run `ns competition start --item <id>` again when a Builder has
   ended, until all have. A Builder that stops early is handled as any is: read why, then start it
   again or go on without it. One that cannot start keeps its candidate open: settle what the
   refusal names and start again, or go on with the others with
   `ns competition start --item <id> --without <n> --why "<reason>"`, adding `--judges` to ask the
   Judges at once. The record keeps the reason; say it in the receipt too.
3. Judge them once every Builder has ended. Each candidate has a branch and an account, which
   `show` lists. Compare them against the item's criteria, its checks and its evidence: run the
   item's Verify on each branch that claims to pass, and read the changes.
   - Judge `coordinator`: choose, and record it with
     `ns competition judge --item <id> --candidate <n> --why "<reason>"`.
   - Judge names models: start them with `ns competition start --item <id> --judges`. Each reads
     the candidates, changes nothing and records a recommendation. When they have ended, record the
     verdict that stands, with `--by` naming the Judges and how they split; where they disagree,
     your own comparison decides and the reason says so.
   - Judge names the person: record your recommendation, or the models', with `--recommend`, park
     the choice with the recommendation as its default, and carry on with other items. The person
     chooses on the shift's page, and you are told once when they have. If the list is otherwise
     done and no choice has come, the default stands: record it with `--by "the default, no choice
     from the person"`.
   - To combine, name the candidate whose branch is the base with `--candidate` and the others with
     `--with 1,3`, and say in `--why` which part comes from which.
4. Apply the verdict: merge the branch taken into yours; for a combination, bring over the named
   parts from the other branches (cherry-pick the commits, or apply the changes by hand) and
   commit. Resolve any conflict, run the item's gates on the combined tree, and tick only when
   they pass. The branches not taken stay where they are; delete nothing.
5. The command writes the receipt's `## Competition` section: the choice, the reason, and every
   candidate linked to its own account. Keep that section as written when you finish the receipt,
   and add what the merge and the gates showed.

**When you build a candidate** (the prompt names its number): work the item fully, as if yours were
the only one, in your worktree, and commit on your branch. The item's receipt is the Coordinator's:
do not write it. Write your own account to the file
`ns competition account --item <id> --candidate <n>` prints: what you built, the checks you ran with
their results, and what you did not verify. Do not look at the other candidates. Never tick, never
merge. Then stop.

**When you are a Judge** (the prompt names you as one): you change no file of the work and make
no commit. `ns competition show --item <id>` lists the candidates; read the item, each branch's
changes and each account, run the item's checks where you can, and compare against the criteria,
the checks and the evidence, not against taste. Record one verdict with
`ns competition judge --item <id> --recommend --candidate <n> [--with <n,n>] --by "judge <your
number>" --why "<reasons>"`, then stop.

## One shift, three roles

One filled example. `some-id` stands for a `model` line `ns hosts` printed under `host cursor`.
Copy that id. The word `model` and the word `default` stay off the line. A contract sentence that
names which hosts may be used still limits every helper and reviewer below it. The coordinator's
fallback is the watchman's list, read from the rules file, as
[Moving the coordinator](https://github.com/orwa-mahmoud/nightshift/blob/main/docs/how-it-works.md#moving-the-coordinator) describes.

Codex coordinates. Cursor builds, on a named model and an effort. Claude Code reviews. Each role
has its own fallback, in order. Antigravity is the last helper and the last reviewer.

```json
"agents": {
  "coordinator": {
    "host": "codex",
    "model": "",
    "effort": "",
    "fallback": [
      { "host": "claude", "model": "", "effort": "" },
      { "host": "cursor", "model": "some-id", "effort": "high" }
    ],
    "waitMinutes": 20
  },
  "builder": {
    "host": "cursor",
    "model": "some-id",
    "effort": "high",
    "fallback": [
      { "host": "claude", "model": "", "effort": "" },
      { "host": "antigravity", "model": "", "effort": "" }
    ]
  },
  "reviewer": {
    "host": "claude",
    "model": "",
    "effort": "",
    "fallback": [
      { "host": "codex", "model": "", "effort": "" },
      { "host": "antigravity", "model": "", "effort": "" }
    ]
  }
}
```

The contract that matches those defaults:

```text
Helpers may use Cursor, Claude Code or Antigravity. Use at most one helper.

Builder: cursor model some-id effort high
Review: claude
Fallback: claude; antigravity
```

An item's own `Builder:`, `Review:` and `Fallback:` lines replace these for that item. With none,
the contract lines win, then this `agents` block, then a host `ns hosts` shows as installed and
signed in. Start the run with `ns start-shift --plan <name> --host codex --background`. Hand an item
out with `ns start-agent --item <id> --host cursor --model some-id --effort high`. The same model
and effort can be omitted when `agents.builder` already records them. Cursor is launched with
`--model some-id-high`, because an effort is joined onto the model id. Start the review, after the
commit, with `ns start-agent --item <id> --host claude --review`.

When the Cursor helper stops or never starts, start `claude`, then `antigravity`, and say each
move in the receipt. When the reviewer stops, start `codex`, then `antigravity`, from
`agents.reviewer.fallback`. When Codex cannot continue, the watchman starts Claude Code after
`waitMinutes`. When Claude Code cannot continue, it starts Cursor at `some-id` and effort `high`.
A custom worker, when you add one under `agents.custom`, is another helper or reviewer named
with `--worker`. [Owner knobs](https://github.com/orwa-mahmoud/nightshift/blob/main/docs/knobs.md#workers)
is every field, including `waitMinutes` and `agents.custom`.
[Commands](https://github.com/orwa-mahmoud/nightshift/blob/main/docs/commands.md#models-effort-and-which-hosts-are-installed)
is `ns hosts` and the flag spelling.

**When you are the helper** (the prompt names you as one): read your item with `ns punch-list item
<id>`. The contract, the gates and the deadline are your parent's, and so are its records: the
item's receipt goes in the shift's receipts folder, and your snags, parked decisions and log lines
go in the shift's snag log, parking lot and shift log, which the coordinator writes too, so add to
them by appending, never by rewriting them. Work only that item, in your worktree, and commit it on
your branch. When the prompt says you are resuming, continue from the commits and uncommitted files
already in the worktree; do not start the item over. Never tick it, never edit the punch list,
never merge: the coordinator does those. Then stop; your first stop ends your run.
