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

On the plan's page, or with `ns plan-settings`, for the whole shift:

```bash
ns plan-settings --plan "Night work" --main "claude model opus effort high" \
  --builders "at most 3 at once: 2 × cursor model grok; 1 × codex"
```

`Main` is the Coordinator. `Builders` is how many may work at the same time and, after the colon, which ones;
`none` means the Coordinator works alone. Reviewers, Judges and the Builders of a competition are outside
that number.

The Coordinator works too, beside its Builders, and merges each one's work as soon as it ends. With
`--coordinator "directs only"` it builds nothing itself, and waits while as many Builders work as allowed.

On one item, or for every item with `--builder`, `--review` and `--fallback`:

```text
# 1. Stream the export endpoint.

- [ ] Done

- Touches: `src/export/`
- Builder: cursor model grok
- Review: claude as "Ada" (k3x9)
- Fallback: claude; codex
```

Each line takes a host, then an optional `model`, `effort`, character and skills. `Review:` can name several
Reviewers, separated by `;`. A `- Reviewing:` line says how they agree: `coordinator` (the default: each
finding is fixed, or the Coordinator leaves it with a reason), `majority vote` or `everyone approves`. A
`- Review rounds:` line, such as `soft 2, hard 3`, limits how often the work is reviewed, and
`- Review message:` holds what a late Reviewer is told. `Touches:` names the files the item changes, so items that share none can be worked side by side. `Fallback:` takes over in the same
worktree when the Builder gets stuck, fails or runs out of usage. A line left out falls back to the
project's defaults: `ns agents` prints them, and [Agents](knobs.md#agents) explains each field.
`ns character list --plan "<name>"` shows every agent the plan names as it would work, with what stands in
its way.

Builders need Git commits, so a plain folder is worked by the Coordinator alone. An agent runs as a process
of its own on the host its line names. On Claude Code the Coordinator may use a subagent of its session
instead; the subagent has the same worktree, limit, review and records, and ends when the session does.

## Two accounts of one agent

Claude Code and Codex can be signed in more than once. On the Agents page, **Add a connection →
Another account** gives the second one a name, and the agent's own sign-in opens for it. Each account
has a settings folder of its own, in your Nightshift folder under `accounts/`, where the agent keeps
its sign-in; Nightshift never reads or copies it. The plugin is installed in each account's folder,
and that account's sessions, usage and limits are read from there. Cursor keeps one sign-in for the
whole computer, so it stays at one account.

A line of a plan names an account after the agent, wherever it names an agent:

```markdown
- Main: claude model opus
- Builder: claude/work model sonnet
- Fallback: claude/work; codex
```

An agent without a name after it runs on that agent's default connection. A shift moves to another account
only when its fallback list names it.

## From a Builder to the shift

1. The Coordinator starts the Builder (`ns start-agent --item <id>`), and the Builder commits on its branch.
2. When the plan asks for a review, a Reviewer (`--review`) reads the work where it is. It records each
   problem and then a verdict on a page of its own beside the item's receipt.
3. Findings go back to the Builder, or to a replacement, in the same worktree
   (`--follow-up "<what to fix>"`). The fixed work gets a new review.
   Several Reviewers read the same work, each on its own page, and the fixed work is read by all of them
   again. Where they vote, the vote decides, and a finding that was outvoted stays listed.
   Rounds have no limit unless the plan sets one. With `soft 2, hard 3`, the third review is asked to wrap
   up: only real findings, each with how to fix it, or your own words from the `Review message:` line. No
   fourth one starts. The Coordinator then settles each open finding, and the shift log says so.
4. `ns integrate --item <id>` merges the work into the shift. It refuses while the Builder works, while a
   review reads, while a finding is open, or when the work changed after its review, and names the command
   that moves it on. A terminal you left open in the Builder's folder holds nothing up. Files Git ignores
   that may belong to the work are named before the merge, since a merge leaves them behind.
5. The Coordinator runs the checks on the merged work and ticks the item.

Nothing can be written in a worktree while a review reads it. A finding can be left as it is, with the
reason (`ns review set-aside`), and a review that cannot be made can be skipped, with the reason
(`--without-review`); both stay on record. With `--commits coordinator`, Builders leave
their edits uncommitted and the Coordinator commits them once they are reviewed.

Work merged by hand needs the same review: `ns integrate` says so before the item is ticked. A commit the
Coordinator makes to reviewed files for another item is told apart with `--commits-of <item>`.

While agents work, the Coordinator's turn can end: the shift stays armed, your messages are answered, and
the Coordinator goes on when an agent finishes, fails or goes quiet. That comes from `ns wait-agents` on a
host that reports the end of a background command, and otherwise from the watchman, so a background shift
with `watchMinutes` at `0` waits in its own session.

## Every agent is on record

A shift's page shows each agent that works on it: the Builders, Reviewers and Judges that `ns start-agent`
starts, and the ones nobody told Nightshift about. Those show as helpers.

- **One short question.** `ns ask-agent --host codex "Is this migration safe to run twice?"` asks another agent
  and prints its answer. It takes no item and no worktree. Claude Code, Codex and Cursor (Grok Build) only
  read while they answer.
- **A command that runs another agent,** such as `codex exec …`, is seen as it begins and as it ends.
- **An agent a script left in the background** is found by its process, which the shift's watchman looks for
  every half minute. The program of an agent that `ns start-agent` started is that agent, and no helper.
- **Agents a script of the shift ran by the hundred** are over between two looks. The Coordinator puts them on
  record itself with `ns record-agents`: how many they were, their model, from when to when, and their tokens.
- **A subagent of the conversation** shows by its name and its task, where the host keeps its own record of it.

Each has a record in the shift's `runtime/helpers/`: the agent and its model, what it was asked, when it began
and ended, how it ended, and its tokens where its program tells them. It stands at an item only when the
command, the question or the task names one by its id or its whole title, or when the agent that started it
works on one. Otherwise its item reads as not known.

What stays unseen: an agent on another computer, one that a script starts and that is gone before the next
look, and one started from a script outside the shift's own conversations. On Windows an agent whose script
has already ended cannot be told from one of yours, so it is left out. Without a watchman a script's agents
are looked for only while `recordComputerUse` is on.

## Worktrees leave by themselves

A Builder's worktree is deleted once its work is safe in the shift's branch: its item is ticked, its review
and judging are done, its work is merged in every repository, and no check of it last failed. The folder goes
whole, with every file Git ignores in it, such as an `.env`, build output or a report. The branch, the
commits, the receipt, the reviews and the votes stay.

Every agent is told so when it starts, the Coordinator about the shift's own worktree, with the folder
that keeps what must stay: `keep/<role>-<item>/` in the shift's folder, outside the worktree. The result of an
experiment or a benchmark goes there. It is archived with the shift, and Git does not share it.

The Coordinator decides about two things. It is told of each file and each program once, again only
when there is another one, and the folder goes once it has decided:

- **Changes nobody committed.** It commits and merges what still counts, or discards it. Later items build on
  the merged work, so what was left out of it is usually worth nothing any more.
- **A program at work in the folder**, such as a server or a terminal. It stops the program, or leaves it when
  there is a reason to. Git's own file watcher is ended for that folder alone, without a question.

The shift log says what was chosen and why.

A worktree also stays, and `ns status` and the shift log say why, when it holds a commit that is not in the
shift's branch or a Git command that was not finished, when it is locked, when its folder cannot be reached,
and when its repository has submodules, which Git removes only by force. Put that right, then run
`ns release-worktrees` to try again at once; `--check` only says what would happen. A candidate its
competition did not take stays for comparison until the shift is archived.

### A worktree whose agent was not told

An agent started by an earlier version never heard that its folder goes. Its worktree keeps the files that may
exist nowhere else: a copied-in file that was changed, and a file Git ignores that may be somebody's. `ns
status` names them. Two kinds do not count:

- **What the project makes again.** List such files and folders in `rules.json`, by their paths from the
  repository's top, and they are not read. In a project of several repositories, a path that starts with a
  repository's name or folder is that repository's.

  ```json
  "disk": { "madeAgain": ["reports/latest.json", ".scan/"] }
  ```

- **Build output.** An ignored folder called `node_modules`, `dist`, `build`, `target`, `coverage` or the like
  counts as a tool's when it stands at the project's top or beside a build file such as `package.json`,
  `Cargo.toml` or `Makefile`, or when the tool left its mark in it, such as `CACHEDIR.TAG` or `lcov.info`. It
  is read first, and keeps the worktree when it holds a source file, a document, a script, an environment
  file, a key, a database, something named as a note or a backup, a file the agent wrote there with its
  editing tool, or a repository with work of its own.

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

Your own checkouts are never touched. The shift's own worktree leaves at Archive once nothing in it would be
lost: a branch holds each of its commits, merged or not, no file is only there, and no program runs from it.
What a build or an install makes again goes with it. When one of these does not hold, the app's Archive window
[says what it found and asks you](app.md#programs-that-run-from-a-shifts-worktrees); from the command line the
folder stays.

What a build or an install made in a worktree goes before the worktree does: once every shift that worked in
it is finished or archived and nothing was built there for a day, Nightshift clears its build output, as
**Clear it** in **Health** does. It looks as a shift ends and, while the app is open, once a day. Your files,
changes nobody committed, reports and evidence stay, and a build makes the rest again.

To keep every worktree with its build output, the shift's own at Archive included, set `shift.autoRemoveMergedWorktrees` to `false` in
`rules.json`, or turn off **Remove merged folders** in the app's settings.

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
