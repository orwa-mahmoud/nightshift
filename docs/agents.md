# Agents and competitions

One agent can do a whole shift alone. A plan can also give items to others, have finished work reviewed,
and let several agents solve one item and keep the best solution. Every agent has one of four roles:

| Role | What it does | Where it works |
| --- | --- | --- |
| **Coordinator** | Directs the shift: works items itself, hands others out, merges, runs the checks and ticks | The shift's own worktree |
| **Builder** | Builds one item, or one candidate of a competition | A worktree and a branch of its own |
| **Reviewer** | Reads finished work before it is merged, and gives a verdict | In place: it reads the Builder's worktree and changes nothing |
| **Judge** | Compares the candidates of a competition | In place: it reads every candidate's worktree and changes nothing |

Status, the log and the receipts name an agent by its role and item: "the Reviewer of item ab12", "Builder
2 of item ab12". A role is the job and its limits. A [character](characters.md#in-a-shift) is separate: your
own instructions and skills for the agent that does the job. An agent's line may name one, and a plan that
names none works as it always has. The skills themselves are read only when the work calls for them.

## Say who works

Under `## Shift` in a plan, for the whole shift:

```text
## Shift

- Main: claude model opus effort high
- Builders: at most 3 at once: 2 × cursor model grok; 1 × codex
```

`Main` is the Coordinator. `Builders` is how many may work at the same time and, after the colon, which ones;
`none` means the Coordinator works alone. Reviewers, Judges and the Builders of a competition are outside
that number.

The Coordinator works too, beside its Builders, and merges each one's work as soon as it ends. With a line
`- Coordinator: directs only` it builds nothing itself, and waits while as many Builders work as allowed.

On one item, or for every item when the line stands in the contract:

```text
- [ ] **1. Stream the export endpoint.**
  - Touches: `src/export/`
  - Builder: cursor model grok
  - Review: claude as "Ada" (k3x9)
  - Fallback: claude; codex
```

Each line takes a host, then an optional `model`, `effort`, character and skills. `Touches:` names the files
the item changes, so items that share none can be worked side by side. `Fallback:` takes over in the same
worktree when the Builder gets stuck, fails or runs out of usage. A line left out falls back to the
project's defaults: `ns agents` prints them, and [Agents](knobs.md#agents) explains each field.
`ns character list --plan "<name>"` shows every agent the plan names as it would work, with what stands in
its way.

Builders need Git commits, so a plain folder is worked by the Coordinator alone. An agent runs as a process
of its own on the host its line names. On Claude Code the Coordinator may use a subagent of its session
instead; the subagent has the same worktree, limit, review and records, and ends when the session does.

## From a Builder to the shift

1. The Coordinator starts the Builder (`ns start-agent --item <id>`), and the Builder commits on its branch.
2. When the plan asks for a review, a Reviewer (`--review`) reads the work where it is. It records each
   problem and then a verdict on a page of its own beside the item's receipt.
3. Findings go back to the Builder, or to a replacement, in the same worktree
   (`--follow-up "<what to fix>"`). The fixed work gets a new review.
4. `ns integrate --item <id>` merges the work into the shift. It refuses while the Builder works, while a
   review reads, while a finding is open, or when the work changed after its review, and names the command
   that moves it on. A terminal you left open in the Builder's folder holds nothing up. Files Git ignores
   that may belong to the work are named before the merge, since a merge leaves them behind.
5. The Coordinator runs the checks on the merged work and ticks the item.

Nothing can be written in a worktree while a review reads it. A finding can be left as it is, with the
reason (`ns review set-aside`), and a review that cannot be made can be skipped, with the reason
(`--without-review`); both stay on record. With `- Commits: coordinator` under `## Shift`, Builders leave
their edits uncommitted and the Coordinator commits them once they are reviewed.

Work merged by hand needs the same review: `ns integrate` says so before the item is ticked. A commit the
Coordinator makes to reviewed files for another item is told apart with `--commits-of <item>`.

While agents work, the Coordinator's turn can end: the shift stays armed, your messages are answered, and
the Coordinator goes on when an agent finishes, fails or goes quiet. That comes from `ns wait-agents` on a
host that reports the end of a background command, and otherwise from the watchman, so a background shift
with `watchMinutes` at `0` waits in its own session.

## Worktrees leave by themselves

A Builder's worktree is removed once nothing needs it: its item is ticked, its review and judging are done,
its work is in the shift's branch in every repository, no check of it last failed, and no agent works in it
or reads it. The branch, the commits, the receipt, the reviews and the votes stay.

A worktree stays, and `ns status` and the shift log say why, when it holds something that may exist nowhere
else or that Git will not let go:

- changes that are not committed, or a file Git ignores that may be somebody's, see below;
- a commit that is not in the shift's branch;
- a copied-in file that no longer reads as the one in your checkout;
- a Git command that was not finished;
- a lock, submodules, which Git removes only by force, or a folder that cannot be reached.

Put that right, then run `ns release-worktrees` to try again at once; `--check` only says what would happen.

Two kinds need nothing from you. A candidate its competition did not take stays for comparison until the
shift is archived, and `ns status` says so. A worktree with a process in it, such as an open terminal or a server left running,
goes by itself once nobody is in it.

### What the project makes again

A report, a scan result or a cache that a command of the project writes keeps a worktree too, since Git
ignores it and your checkout has no copy. List such files and folders in `rules.json`, by their paths from
the repository's top, and they keep no worktree:

```json
"disk": { "madeAgain": ["reports/latest.json", ".scan/"] }
```

What is in a listed folder goes with the worktree without being read, so list only what a command makes
again. An `.env`, a key, a database or a note outside the list still keeps the worktree. In a project of
several repositories, a path that starts with a repository's name or folder is that repository's.

### What counts as build output

An ignored folder called `node_modules`, `dist`, `build`, `target`, `coverage` or the like is deleted with
the worktree only when it is a tool's: it stands at the project's top or beside a build file such as
`package.json`, `Cargo.toml` or `Makefile`, or the tool left its mark in it, such as `CACHEDIR.TAG` or
`lcov.info`. The same name among the sources, such as `src/build`, keeps the worktree.

A tool's folder is read first. It keeps the worktree when it holds a source file, a document, a script, an
environment file, a key, a database, something named as a note or a backup, a file the agent wrote there with
its editing tool, or a repository with work of its own. A file that is committed, is in your checkout too, or
came with an installed package does not count.

What this cannot tell:

- A file with an ordinary name that a shell command wrote into a tool's folder, such as a data
  file or a bundled script in `dist`, reads as the tool's and goes with the folder. So does one added to an installed package within a
  minute of its installation, or an edit to a package's own `.js` or `.css`.
- A build whose output folder stands among the sources with no mark of the tool keeps the worktree, and so does
  one that writes documents or sources into its output. Copy what you need, then use the command it gives.
- Folders that take longer than a minute to read keep the worktree.
- Windows does not say which process is in a folder; it refuses to move one in use, which keeps the worktree.

### What archiving leaves

Archiving tries every worktree of the shift once more. A candidate its competition did not take goes then,
once the work that was taken is merged: its branch and commits stay. Set `disk.keepNotTaken` to `true` to
keep it. For each worktree that stays, the command says why and how much room it takes, and the app shows the
same on the shift's page, after archiving from the **Shifts** list, and in **Health**.

Nothing works on an archived shift, so you can take such a worktree away with what it holds. **Remove** in
the app first names every file that would be lost. So does `ns release-worktrees --worktree <path>`, which
ends with the command that removes it. If anything in it changed since you were shown those files, it stays.
One in use, locked, on another branch, with a commit that is on no branch or with a merge that is not
finished stays in any case.

Your own checkouts are never touched, and the shift's own worktree leaves at Archive, once its branch is
merged into your checkout.

To keep every Builder's worktree, also at Archive, set `shift.autoRemoveMergedWorktrees` to `false` in
`rules.json`, or turn off **Automatically remove merged Builder worktrees** in the app's settings.

## Competitions

For an item where the best way is not clear, or where a wrong result costs the most, ask for several
solutions and keep the best:

```text
  - Candidates: 3, all at once
    - claude model opus
    - codex
    - cursor model grok effort high
  - Judge: claude; codex; cursor
  - Judging: majority vote
```

A line under the number names who builds one candidate; a candidate without a line is built by the item's
own Builder. The pace is `all at once`, `in groups of 2` or `one after the other`. Each candidate is built
apart from the others and keeps its number when its Builder is started again. An item without these lines is
built once.

`Judge` is `coordinator` (the default), `person` for you, one or more agents, or `person after` any of those.
`Judging` is how the winner is found:

| Judging | How it works | When nobody wins |
| --- | --- | --- |
| `coordinator decides` (the default) | The Judges each recommend a candidate. The Coordinator compares the evidence and chooses. | |
| `majority vote` | Each Judge votes for one candidate. More than half of the Judges named wins, so two votes of three. | The Coordinator decides, and records the reason |
| `ranked voting` | Each Judge ranks every candidate. More than half of the ballots wins. Otherwise the last candidate leaves, its ballots move to their next choice, and the count runs again. | The same: a tie for last place stops the count, and the Coordinator decides |

A vote's winner binds the Coordinator. With `person`, the result comes to you as a decision and yours is the
final word; with no answer by the end of the shift, the recommended candidate is taken.

- A ballot names the commits the Judge read. When a candidate changes afterwards, the Judges are asked again.
- A Judge that never started still owes its vote. The Coordinator starts it again, or goes on without it and
  records why.
- Winning is not passing. The winner is merged only when the item's checks pass.
- The candidates not taken keep their branches.

`ns competition show --item <id>` prints the candidates, the ballots and the count. The item's receipt says
which candidate was taken and why, and the app's shift page shows the same. The steps the Coordinator follows are in the
[agents reference](../plugins/nightshift/skills/nightshift/references/shift/agents.md#competitions).

---

[One shift across several repositories](repositories.md#one-shift-across-several-repositories) · [Characters and skills](characters.md#characters-and-skills) · [Documentation index](README.md#documentation)
