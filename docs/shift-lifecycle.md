# A shift from plan to archive

A shift keeps one folder from its first planning session to the archive. This page follows that
folder, and the things you can do on the way: choose the branch, pause and resume, set a deadline,
give a running shift more time, and change one of its rules.

## One folder

| When | Where the folder is | What moves it |
| --- | --- | --- |
| Planning | `.nightshift/plans/<name>/` | The first planning session, or `ns plan-new`, makes it |
| Working, paused, stopped or finished | `.nightshift/shifts/<name>/` | Start moves the whole folder, once |
| Filed | `.nightshift/archive/<name>/` | Archive moves the whole folder |

The name comes from the plan's title: a plan titled Night Work uses `plans/night-work/`,
`shifts/night-work/` and `archive/night-work/`. It keeps the title's letters and digits, of any script, and
two plans with different titles never share a folder. A plan may begin under a working title; its folder takes
the title's name when you leave the plan room. A second shift of the same name ends in `-shift-2`. What
makes a shift itself is the identity kept in its folder, never its name.
[`shifts.layout` and `archive.layout`](knobs.md#shift-handoff-and-archive) name the folders by date or by
shift id instead.

```text
.nightshift/shifts/night-work/
├── README.md            the home page: the contract, then every item with its state and its receipt; a closed item shows how it was closed
├── contract.md          your rules for the work
├── gates.md             the checks the work must pass
├── items/               one file for each item, 01-<title>-<id>.md
├── plan-record.md       who proposed, approved and started it
├── discussion.md        the planning discussion, with decisions/ beside it
├── receipts/            what each item delivered, the index and the morning receipt
├── inbox/               the decisions, findings and messages of this shift
├── agents/              one folder for each Builder, Reviewer and Judge
├── rules.json           the rules that hold for this shift alone, and who works it
├── profile.md           the profile the plan was made from, copied whole
└── runtime/             the deadline, the shift log, usage, evidence and the runtime's own files
```

Start reading at `README.md`. It links the contract and every item in order; an item links to the contract, the
items before and after it and its receipt, and the receipt links back. The links lead to the files beside them,
so they work in an editor, on GitHub, and in every place the folder moves to. A waiting plan has the same files.

Those files are the punch list. The number in an item's file name is its place, and the id after the title never
changes. Edit any of them by hand, then run `ns pages`: it renames the files that follow a new title or place,
mends the links between them, and brings each filed shift's home page up to date with its list.

A file appears when something needs it. `ns path <key>` prints where one is, and `ns path --list` names
every key. What the shifts of a project share stays at the top of `.nightshift/`: the rules, the drafts,
the project's inbox and its list of decisions, the catalogs and the schedules. The
[state map](../plugins/nightshift/skills/nightshift/references/shift/state-map.md) names every file and who
writes it.

A shift's folder is made when the shift is: Setup makes none, and a folder that holds no work is passed
over by a command that names no shift, such as Archive.

## Start, and the branch it works on

`/nightshift:start` works the shift that has open items, or offers your plans. From a [terminal](commands.md#terminal-controls):

```bash
ns start-shift --plan "Night Work" --host claude
ns start-shift --plan "Night Work" --host claude --background
```

The first goes on in the conversation that asked. The second starts a headless agent and its watchman, and
leaves your conversation free. Start checks everything before it moves the plan's folder, so a refused
start leaves the plan where it was. Running the same command again finishes a start that was cut short, and
never makes a second shift. A start nobody watches, scheduled or from the command line, never waits to
choose a profile and goes on with no profile of the plan's own: the shift takes the project's settings,
and Nightshift's own where the project says nothing.

In a conversation above [`shift.freshSessionAboveTokens`](knobs.md#shift-handoff-and-archive), the first
stops before the plan moves and offers a fresh session, as `ns start-shift --shift` does before a paused shift
goes on. It prints what to add to the command for each answer: `--background` for the fresh session, or
`--no-offer` to stay in this conversation.
Where no worker of the agent can be started, or one would stop at its first prompt, as Codex's own worker may,
the fresh session is a new chat, which adds nothing to the command: you run Start there. For an agent of
another host that cannot be started there, the start is refused.
On Codex, when Nightshift's hooks are trusted, they show you that offer themselves: a typed Start is
turned back with the offer before the model runs, and after `start-shift` stops for the offer you
see the same text. Nothing starts in that conversation until you send Start again to stay, or you
start it in a new chat. `--for-later` prepares a shift for a later start and makes no offer.

A shift started from a plan works in a Git worktree of its own, so your checkout stays as it is, unless you
name the branch you are on: then it works in the checkout itself. The branch is your choice:

| You want | Say |
| --- | --- |
| This exact branch | `--branch feat/export`: your current branch, an existing one, or a new one from the remote's default branch |
| The agent to name it | Nothing. The Coordinator names the branch from the plan and the repository's own naming before the first commit |
| The agent to name it your way | `--branch-instruction "name it after the main feature"` |

A name Git does not accept, such as one with spaces, is refused before anything starts, with what is wrong
with it. So is a branch that is checked out somewhere else, because Git gives a branch to one worktree at a
time. On a disk that ignores case, as on most Macs and on Windows, `Main` is the branch `main`. When the
Coordinator does not name the branch, the shift goes on as `shift/<date>-<name>`, or a name like it when
another branch stands in the way.

Once the branch holds a commit, has a Builder's branch made from it or was named by you, its name stays:
`--branch` on a paused shift then says why it goes on on the branch it has. Resume, the Builders and the app's
list of changes all use that branch. When somebody renames it with Git itself, they follow the new name.

## Pause and resume

`/nightshift:stop`, or `ns stop-shift` in a terminal, pauses a shift. So do a deadline that passes with
items open and an item stopped at its [budget](item-budgets.md#item-budgets). A paused shift keeps its whole
folder, worktrees, branch and receipts, and nothing of it is filed, however many of its items are done.
An open item can be marked already done by the owner, and that mark taken back, until the shift is archived.
When that was the last open item, the shift is finished.

A stop is gentle: each agent finishes the command it runs and starts nothing new. Until the last one has left, the
shift's page says **Stopping**, with the command it waits for and how long that has run. Then it says **Paused**
and offers Resume. **Stop now** ends the agents Nightshift started without waiting; it names the commands it
would cut off and asks first. A conversation you opened is interrupted only by you, with Stop in that conversation.

Start resumes it in place, with the same history:

```bash
ns start-shift --shift night-work
```

- It goes on with the agent that worked it, unless `--host` or the plan's `Main:` line names another.
- `--shift` takes the folder's name. `--plan` finds a paused shift too, when one live shift alone has that
  name; with several it lists them and starts none.
- A finished shift, with every item done, is not started again. Write its plan anew and it is another shift.
- A shift an agent works now is not given a second one. The refusal says who works it.
- When the worktree's folder is gone, it is made again on the shift's branch. When the branch is gone as
  well, nothing starts and the refusal says so. If it was only renamed, `ns name-branch --name <its name>`
  puts that on record.
- Each pause is on the shift's own page with its reason. Hours in which nothing worked on the shift, such as
  a night the computer slept, count as a pause.

### Go on with a teammate's shift

Where Git shares the records, a shift somebody else started and pushed is yours to go on with after a pull.
Start, Stop, Reset, Archive and the app treat it as they treat your own, with no command of its own.

- **The records** say what is done. Finished items stay finished, and a half-done item goes on from its
  receipt.
- **The code** comes from the shift's branch, so push that branch with the records. Start brings it from the
  remote. When it was never pushed, or holds commits of yours the remote lacks, a `warn worktree` line says
  so and the shift goes on with what is there.
- **Who did what** is in the records: `plan-record.md` has a line for everyone who went on with the shift,
  with their computer and the time, and each receipt names who worked it, and in which session.

Agree on who works it now: two people on one shift at the same time make changes that Git has to merge.

## Deadlines

A shift ends when its list is done, and a deadline is optional: a length the plan chose (on its page in
the app, or `ns plan-settings --length "5 hours"`), hours named to Hunt, or `--hours 5` or
`--until 2026-12-20T18:00` on `ns start-shift`. Open-ended work needs one. At the deadline the agent
finishes the unit in hand and starts nothing new. The agent is told the end time with each item, and
again as soon as it moves.

A deadline that passes while the shift is paused is named and dropped: the shift goes on without one.
`ns start-shift --shift night-work --hours 4` gives it a new one, counted from now.

## Give a running shift more time

Ask for it: in the shift's conversation, in any other conversation of the project, in the app, or in your
own terminal.

```bash
ns extend --hours 2
ns extend --until 2026-12-20T18:00
```

`--hours` adds to the present deadline. It prints the old and the new time, and the shift log keeps both
with your words. A shift with no deadline has nothing to extend, and `ns extend` never shortens one.

## Change a rule during a shift

While a shift is armed, the agent cannot edit the rules. You can still change them by asking:

```bash
ns set-rule elevation.daemons.policy allow --scope shift
ns set-rule stallMax 4 --scope project
```

`--scope shift` holds for that shift and its agents alone. `--scope project` writes the shared
`rules.json` and stays after the shift. A shift that copied its settings at start keeps that copy,
except a new ban, which holds from the next command. A shift started before this version still
takes the project change from the next command. `--unset` takes a value out again. With no shift
armed, edit the file or ask, as always.

A setting a running shift no longer reads, such as `shift.prepare`, is refused for it, with
[where it counts](knobs.md#where-a-setting-counts). A plan that waits takes its own with
`--scope plan --plan <name>`; that changes no running shift, so it needs no request of yours.

## Which messages count

The agent runs `ns extend`, `ns set-rule` or `ns profile-review --apply` for you, and the command checks that you asked. It makes the
change at once only when your whole message asks for exactly that, in English or any other language of the
app:

| Your whole message | What it does |
| --- | --- |
| `extend by 2 hours` · `two more hours` · `another hour` | Adds the hours |
| `extend until 18:00` · `extend the shift to 6pm` | Moves the deadline to that time |
| `allow sudo` · `allow docker for this shift` | Allows the category, for this shift |
| `allow daemons for the whole project` | Allows it for the project |
| `block sudo` | Denies it |
| `set stallMax to 4` | Sets that rule, by its name in `rules.json` |
| `apply the profile kept` | Writes that profile into this shift |

"Please" and "thanks" are fine. Anything more and nothing changes yet: a question, a reason, a condition, a
limit, a second sentence, or a time that could mean morning or evening (`extend until 6`). The agent then
puts one question to you, with the old and the new value, and a plain `yes` makes the change. `no` drops
it. Any other answer leaves it waiting and the question comes again, for half an hour at most. One message
allows one change, once.

Some places cannot ask. An agent that works an item, a background shift and a session the watchman revived
are refused, because nobody is there to answer. Make the change from another conversation, accept it on the
shift's page in the app, or type the command in your own terminal. On Antigravity a bare `yes` does not
count, so write the change itself.

The check stops an agent that decides for itself or follows a file it read. It is hardening, not a sandbox:
the agent runs as your user.

## File it

`/nightshift:archive` moves a finished shift's folder into the archive and carries what is still open to
the project. [Archive and continue](archive.md#archive-and-continue) has the rest, with filing a shift
whose work is unfinished and finishing a filing that was cut short.

---

[Agents and competitions](agents.md#agents-and-competitions) · [Command reference](commands.md#command-reference) · [Documentation index](README.md#documentation)
