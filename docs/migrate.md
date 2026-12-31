# Migrate an existing project

A project set up by an earlier version keeps its files where that version put them. Start refuses it with one
line that names the command below, and Doctor offers the move. The migration takes every record along: shifts
at work, filed shifts, waiting plans, receipts, decisions, settings and the links between them.

A newer version can also have changes to make in a project that is on the current layout already. Start then says
so in one line with the command and starts the shift as usual, and Setup and Doctor offer the changes.

## Move it

Stop any running shift first, then run this in the project's folder.
[Terminal controls](commands.md#terminal-controls) has the one line that gives your terminal `ns`.
The preview changes nothing:

```bash
ns migrate-state
```

It lists every file and folder with its old and new place, every setting and link it rewrites, every conflict,
and what it leaves alone. `--apply` makes exactly those changes:

```bash
ns migrate-state --apply
```

On native Windows: `ns.ps1 migrate-state --project C:\path\to\workspace`, and the same with `--apply`.

| Was | Is now |
| --- | --- |
| `punch-list.md` of a plan, a shift or a filed shift | `contract.md`, one file for each item in `items/`, and `README.md`, the [page that links them](shift-lifecycle.md#one-folder) |
| `runs/<name>/`, with `run/` and `helpers/` inside | `shifts/<name>/`, with `runtime/` and `agents/` inside |
| `run/` | `runtime/` |
| `archive/<group>/runs/<name>/` | a folder of its own in the archive for each shift |
| a plan's file in `staging/plans/`, and its records | `plans/<name>/` |
| `runs` and `workers` in `rules.json` | `shifts` and `agents` |
| the `## Gates` and `## Shift` sections of a contract, for a waiting plan and a shift with work left | `gates.md` beside the contract, and `team` in its `rules.json` |

- It refuses while a shift is armed, a watchman is alive or a lock is held.
- Nothing is deleted, and nothing is overwritten apart from the lists of
  [old decisions](#decisions-in-old-lists), which the preview names. A `punch-list.md` goes only once its new files
  hold every line of it. One that the command cannot split safely stays, and is named
  with the lines it could not place. Two files with different content for one
  place are a conflict: the whole move waits, and both are named. The agent
  [keeps both](#what-the-migration-leaves).
- A contract in the new shape keeps every line you wrote or changed. Only text that still reads exactly as a version
  of Nightshift wrote it goes: the agent has those rules from its skill. The preview says for each plan and shift
  what goes where. A finished or filed shift keeps the contract it was worked by.
- Cut short, it is finished by running it again. Run once more, it says there is nothing to do.
- A signed record is never written again, so `ns verify` says the same before and after.
- Filed shifts that cannot be told apart stay as they were filed, and are named for the
  [agent to settle](#what-the-migration-leaves).
- A waiting plan that a shift already started from, unchanged, stays where it is.
- An approval in a plan's record names the text it was given to. Where the new files read as another revision, the
  plan is named, so that you can approve it again.

The last line of `--apply` says that the migration is complete, or what is left: old records to bring up to date
after a move, a filed shift with no history entry, a planning note that is not filed, a record that could not be
placed, or a file whose place another file holds. When work is left, ask the agent to bring the old records up to
date: the Archive skill settles what the migration left, fills in missing history entries, mends old links and
files the notes. The project works without it.

A workspace newer than your plugin is refused as well: update Nightshift, and never edit `state-version`.

## What the migration leaves

Some records do not say in a way a program can read which shift they belong to. Each is named with the guide the
agent settles it by. The agent reads the records, places each one, and asks you only when they do not say.
Nothing is deleted, and two records that differ are both kept.

- A punch list whose items stand under headings of their own, that has boxes such as `- [~]`, or that has no
  `## Items` heading, is written in the shape the command reads, with every word of it kept, and the next run makes
  its files. The heading an item stood under is kept in the item. A state that nothing says stays unknown, and the agent tells you.
- A planning note is filed with the shift that its title, its items or a link names.
- A filed folder that holds two shifts becomes a folder for each.
- Two copies that differ each go to the shift they belong to, or stay side by side under names of their own.

The agent moves them with one command, which you can use too. It previews first, and `--apply` makes the move:

```bash
ns migrate-state --move archive/2026-01-05/runs/night --to archive/night
```

Both paths start in the records folder. Every link that names what moves follows it, and a private record stays
private. Repeat `--move … --to …` for several moves. It refuses a place that is taken, and a record that the whole
project keeps once, such as its settings.

## Decisions in old lists

Early versions kept a shift's decisions as entries of one list, its `parking-lot.md`. For a filed shift, the
same command gives each of them a file in the shift's `inbox/decisions/`, also in a project that is at the
current folders already. Doctor says when there are some, and the app offers it where you open such a decision.

- Each file has the day of the decision, the shift it was made in, the answer and who gave it, read from the
  entry. An entry with no date takes the day its shift's folder is named by, else the day the shift ended.
  What nobody wrote down stays empty.
- The list becomes a page with a link to each file, and keeps the text around the entries, so an old link to it
  still leads to the decision.
- A decision that has a file already gets no second one.
- One that nobody answered is listed as open under its shift. It does not count among the decisions that wait
  for you, and no question is put to you about it.

The app shows a decision that is still an entry with the same name and the same answer. A new answer or a label
needs the file.

## Snags in old logs

Early versions kept a shift's findings as bullets of one log, its `snag-log.md`. The same command gives
each of them a file in the shift's `inbox/snags/`, for a live shift, the project's log, and a filed shift,
also in a project that is at the current folders already. The preview shows what it will do. The app's
migrate window does the same. Doctor says when there are some.

- Each file keeps every word of the entry: what was found, the evidence, and what was done.
- The log becomes a page with a link to each file, and keeps the text that is no snag, which the command names.
- A snag that has a file already gets no second one.
- Run again, it finds nothing to do.

## Settings filed without their shift

Early versions put a shift's settings, usage readings and findings in a folder of the archive each time it ended,
although the shift itself stayed under `shifts/`. The Archive then listed a shift with nothing in it. The same
command gives them back to the shift they came from, live or filed, also in a project that is at the current
folders already, and removes the folders this leaves empty.

- The settings the shift last ran with go to `.nightshift/shifts/<shift>/runtime/shift-policy.json`.
- When a shift ended several times, each earlier copy stays beside them, with the id of its ending in its name.
- A folder whose shift is not known stays as it is, and is named.

## Copies from the catalogs

The catalogs are one set for every project. The same command takes out of the project what it keeps of them only
to say the same, also in a project that is at the current folders already. Doctor says when there is some.

- A copy that says what every project reads already goes.
- A copy that says the same in several projects is written once for every project first, and then goes. Only this
  project's own copy goes; run the command in each of the others, or use the offer on the app's Catalogs page,
  which covers them together.
- Folders of entries and a template that the project's rules name become yours for every project when every
  project that names some agrees.
- What says something else stays the project's own, and is named. So does a folder inside the project.
- What Git brings to the project's team stays until you choose it: tick it in the app's window, or name it, as in
  `ns migrate-state --team-copy gates/languages/php`. A setting is `gates/--folders` or `gates/--template`.

## A project shared through Git, with several clones

One clone migrates, and the others follow:

1. In one clone, run the migration, then commit and push.
2. In each other clone, pull, then run the same command.

Between the pull and the second step, the shared records of that clone are in their new folders and its private
files (runtime files, evidence, messages) are still in the old ones, where the ignore file keeps them out of
Git. Start waits until the migration has run. It puts each private file into the folder of its shift. A file whose
place another file holds stays and is named, for the agent to [settle](#what-the-migration-leaves).

Clones that each migrated before they pulled hold the same records, so they merge as usual. Keep the old lines
in `.nightshift/.gitignore` until every clone has migrated. Everyone needs a version of Nightshift that knows the
new folders.

## Commands and settings with new names

An old command, flag or setting does not run beside the new one. Typed by hand it ends with one line that names
the current one, and changes nothing.

| Was | Is now |
| --- | --- |
| `ns start-run` | `ns start-shift` |
| `ns start-helper` | `ns start-agent` |
| `ns workers`, `--role helper` | `ns agents`, `--role builder` |
| `ns attempts` | `ns competition` |
| `--run <name>`, `NIGHTSHIFT_RUN` | `--shift <name>`, `NIGHTSHIFT_SHIFT` |
| `Worker:`, `Helpers:`, `Attempts:`, `## Run` in a plan | `Builder:`, `Builders:`, `Candidates:`, and the plan's settings |

Plans with the old lines are still read. Scripts of your own and scheduled entries need the new names: Doctor
reads the entries registered with launchd, cron, systemd or Task Scheduler, and names each one that no longer
starts with what to write instead. It changes none of them. Entries that still work are not mentioned.

## Older planning records

Earlier layouts kept a plan's record and the planning notebook outside the plan's folder, in
`staging/records/` and `staging/plan-record.md`. One that names the revision a shift worked from belongs to
that shift, and joins it. Doctor and the preview say which.

```bash
ns repair archive --check                                      # what would be filed, and what still has to be placed
ns repair archive                                              # file the ones that are proven
ns repair archive --file <record> --shift <name>               # file one you or the agent placed
```

A record that shares only a name with a shift, and a discussion nobody closed, are listed with the command that
files them, and the agent reads which shift each is of. The records of a waiting plan stay, and so do those the repository your team shares
tracks: they are the team's.

---

[Troubleshooting](troubleshooting.md#troubleshooting) · [A shift from plan to archive](shift-lifecycle.md#a-shift-from-plan-to-archive) · [Documentation index](README.md#documentation)
