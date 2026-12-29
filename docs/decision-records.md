# Decision records

People on one team use different AI tools, and each tool keeps records of its own. An agent that does not see why
a choice was made decides it again, or quietly undoes it. A few months later so does a person.

A **decision log** keeps those reasons in the project's own repository: `docs/decisions/`, one short markdown record
for each significant product or architecture decision, with what was chosen, why, and what was rejected. Every
tool can read it, and so can anyone without one. Nightshift adds it to a project, reads it before it plans, and
writes to it as it works.

It is not the list of [parked decisions](shift-lifecycle.md#one-folder) Nightshift keeps in
`.nightshift/`. Those are the questions of your shifts, most of them small, and they are private unless you share
them. The log holds the few decisions the whole team goes by.

## Inside or outside

[Setup](setup.md#defaults) asks where the project's big decisions are kept:

| | Inside Nightshift | Outside, in the repository |
| --- | --- | --- |
| Where | With Nightshift's other decisions, in `.nightshift/` | The decision log, `docs/decisions/` |
| Who sees them | You, or your team once you [share the records](setup.md#defaults) | Everyone with the repository, with any tool |
| What is created | Nothing | The files below, once you agree |

Inside is the default. A decision has one record, in the place you chose, so no two copies can come to disagree. With
the log, Nightshift still keeps the question it asked you and your answer, and names the record there.

You can add the log later. Decisions Nightshift already keeps stay where they are.

## Add it to a project

Answer **outside** in Setup, or say it in a conversation in the project at any time:

> Add a decision log to this project.

The agent first lists every file it would create and every file of yours it would add to, and writes nothing until
you say yes. No file is replaced, every line you have stays, and nothing is committed. Asked a second time, it says
that the log is there.

| File | What it is |
| --- | --- |
| `docs/decisions/README.md` | How the log works, and what deserves a record |
| `docs/decisions/config.yml` | The source folders whose changes need a record, or a tick that no decision changed |
| `docs/decisions/_templates/` | One template for a single decision, and one for a feature that is tuned over time |
| `docs/decisions/global/<date>-decision-records.md` | The first record: that decisions are kept here |
| `scripts/decisions.py` | Finds and checks records. It needs Python 3.9 or later and nothing else |
| `AGENTS.md` | Gets a section that tells every agent to look the records up before it plans a change |
| `CLAUDE.md` | Gets the line `@AGENTS.md`, so that Claude Code reads that section too |
| `.github/workflows/decisions.yml` and the pull request template | The check on pull requests, for a repository on GitHub |

There is no setting for it: a project has the log when the files are there. Commit and push them, and the team has
it too.

A project that keeps decision records in another format, such as a `docs/adr/` folder, is not offered this one.
Nightshift reads its records as they are.

## Look a decision up

Run these from the top of the repository:

```bash
python3 scripts/decisions.py affects AGENTS.md
python3 scripts/decisions.py index
python3 scripts/decisions.py index global
python3 scripts/decisions.py validate
```

- `affects` lists the records that govern the files or folders you name, one or several. A record of a folder
  governs every file below it.
- `index` lists every record, or those of the modules you name. `--all` adds the ones that were replaced.
- `validate` checks that every record is well formed, and names the file and the line of one it cannot read.

Without Python, search `docs/decisions/` for the file's path and for each folder above it. The paths a record governs
stand below its `affects:`.

## What an agent does with it

**With Nightshift,** the [plan room](plan-room.md#the-planning-discussion) looks up the records of the files in question
before it proposes an approach. When your request goes against an accepted record, it names the record and its reason,
and asks which of the two changes. An item that changes a decision says which record it writes.

A shift looks the records up before each item and writes a record together with the code. A bug fix or a refactor
gets none, a detail of a feature gets one line in that feature's log, and a significant decision gets a record of its
own. The agent never goes against an accepted record by its own choice. When an item of your plan does, and the plan
does not mention it, the item is built as you wrote it and flagged: the new record is `proposed`, the old one stays
in force, and the question waits for you on the [morning page](morning-receipt.md#the-morning-receipt).

**Without Nightshift,** any agent that reads `AGENTS.md` finds the section there. It looks the records up with the same
command, names the ones your change touches, and stops to tell you when your request goes against one.

## Turn `proposed` into `accepted`

Only `accepted` records are binding. A `proposed` one is a decision nobody has approved yet, such as a default a shift
chose for you. `affects` lists both, each with its status.

- **A question of a shift.** Approve it in the app under **Decisions**, tell the agent, or run
  `ns decide <id> approve` in [a terminal](commands.md#terminal-controls). A shift that still runs changes the record at
  once. Otherwise the next planning conversation or shift does it before anything else: the new record becomes
  `accepted`, and the one it replaces `superseded`.
- **By hand.** Change `status: proposed` to `status: accepted`. When the record names another one under `supersedes:`,
  set that one to `status: superseded`. Then run `python3 scripts/decisions.py validate`.

When you turn the decision down, the record goes together with the code that follows it.

## The check on pull requests

On GitHub, a pull request that changes a file under one of the `watched_paths` of `docs/decisions/config.yml` passes in
either of two ways:

- it adds or changes a record that governs one of those files, or
- **No decision change** is ticked in its description.

The same check runs `validate`. It works for everyone who opens a pull request, and nobody has to set anything up in
their clone. Elsewhere, have your own CI run the two commands of the workflow.

## Tell your team

Paste this where your team talks, and change what does not fit:

```text
Team, we're adding a Decision Log to the repo.

*What it is*
A folder (docs/decisions/) with one short record per significant product or architecture decision: what we chose, why, and a link to the evidence (spec, PR, or request).

*Why we need it*
The codebase is growing fast and we all build with AI agents. Agents don't know why past choices were made, so they re-decide things or quietly undo them. So do we, a few months later. Before planning a change, the agent now looks up the records for the files it will touch.

*Why markdown*
- Lives in the repo and is versioned with the code
- Works with any tool: Claude Code, OpenCode, or no agent at all
- Cheap for agents to read, and they load only the records that apply
- Easy for us to read and review

*How the industry does it*
This is the Architecture Decision Record (ADR) practice, in use since 2011 and common in engineering teams. Teams working with AI agents now pair it with an AGENTS.md file so the agent follows the same process as the developers.

*What changes for you*
1. Nothing to set up in your clone. To look a decision up: python3 scripts/decisions.py affects <file>
2. A pull request that changes the code we watch (the folders in docs/decisions/config.yml) adds or updates a record that covers it, or ticks "No decision change" in its description. A check on the pull request looks at this.
3. Bug fixes and refactors tick "No decision change". Small changes add one line to a feature's log. Only big decisions need a new record, and your agent drafts it.
4. A good habit that nothing checks: end the commit message with "Decision: <record id>".

Details are in docs/decisions/README.md. Ask me if anything is unclear.
```

For a repository that is not on GitHub, leave out the second point, and the tick in the third.

---

[Setup](setup.md#setup) · [The plan room](plan-room.md#the-plan-room) · [Documentation index](README.md#documentation)
