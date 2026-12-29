# Add a decision log to a project

Read this before Setup's defaults screen, and when the owner asks for a decision log at any other time.

A decision log is `docs/decisions/` in the project's own repository: one short record for each significant
product or architecture decision, for every person and every agent, with Nightshift or without it. It has no
setting: the files being there is the setting.

## Ask where, in Setup

The defaults screen opens with this question, above its list, unless the project has decision records already:

> Where should this project's big product and architecture decisions be kept?
>
> - **Inside Nightshift** (the default): with its other decisions, in the folder of its records. Only you see them,
>   unless you share the records. Nothing else is created.
> - **Outside, in the repository:** a decision log in `docs/decisions/`, for every person and agent, with Nightshift
>   or without it.

A decision has one record, in the place chosen, and never a copy in the other. **Accept all** keeps `inside`: create
nothing, and read no further. On `outside`, go on below once Setup has printed its summary. An owner who asks for a
decision log has chosen `outside`: do not ask.

## Look first

Look in the repository the log is for. In a workspace of several, ask which; each has a log of its own.

- **The log is there** when `docs/decisions/config.yml` and `scripts/decisions.py` both are. Say that it is
  already there and change nothing. When a part of the table below is missing, name it, and add it only on the
  owner's yes.
- **The project keeps decision records in another format**, such as `docs/adr/`, `doc/adr/`,
  `docs/architecture/decisions/`, or a `docs/decisions/` without `config.yml`. Do not offer the log, and leave those
  records untouched. Say where they are, and that Nightshift reads them as they are.
- **Neither:** go on.

## Show the list, then wait for the yes

Before you write anything, show the owner in one message:

- each file you would create;
- each file of theirs you would add to, and what it gets;
- what you skip because it is there already;
- the folders `watched_paths` would hold;
- the first record: its title, the owner's name and today's date.

Say that every line they have stays and that nothing is committed. Write only on their yes, with the changes
they name, and on a no change nothing. `outside` on Setup's defaults screen asks for this list; it does not
approve it. In a shift, an item that asks for the log is the yes: put the list in its receipt.

## The files

They are in `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/templates/decision-records/`. Copy them as they
are, but for what the last column says. Never replace a file that is there: a path another file of the project
already takes is settled with the owner first.

| In the kit | In the project | What to do |
| --- | --- | --- |
| `README.md` | `docs/decisions/README.md` | copy |
| `config.yml` | `docs/decisions/config.yml` | put the project's own folders under `watched_paths` |
| `_templates/adr.md` | `docs/decisions/_templates/adr.md` | copy |
| `_templates/feature-log.md` | `docs/decisions/_templates/feature-log.md` | copy |
| `scripts/decisions.py` | `scripts/decisions.py` | copy; it finds the records from this place |
| `first-record.md` | `docs/decisions/global/<today>-decision-records.md` | put in today's date and the owner's name, which `ns person` prints |
| `agents-section.md` | `AGENTS.md` | add at the end, unless a `## Decision records` heading is there |
| `workflow.yml` | `.github/workflows/decisions.yml` | GitHub only: copy |
| `pull-request-section.md` | the pull request template | GitHub only: add at the end, unless a `## Decision record` heading is there |

- **`CLAUDE.md`** gets the line `@AGENTS.md` at its end, unless it has it, so that Claude Code reads the section
  too. When one of the two files is a link to the other, the section alone is enough.
- **Adding to a file** is an append that starts with an empty line, never a new version of the file. `AGENTS.md`,
  `CLAUDE.md` or a pull request template that is missing is created with the added text alone.
- **`watched_paths`** are the folders that hold the source people change, taken from what Git tracks
  (`git ls-files`), not guessed. Each one exists. Leave out tests, documentation, generated and vendored code.
- **GitHub only** means that a remote of the repository is on GitHub (`git remote -v`). The pull request
  template may be in `.github/`, the root or `docs/`, in capitals or not; with several in a
  `PULL_REQUEST_TEMPLATE/` folder, each gets the section. Anywhere else leave both files out, take the sentence
  about pull requests out of the first record, and say that no check runs on pull requests there: the two
  commands of the workflow run in any CI.

## Check it, and say what is left

Run `python3 scripts/decisions.py validate` and show its line: it must say 0 errors. With no `python3` on this
computer, say so; the records can still be read and searched.

Then show what was created and added, name any of these paths that Git ignores (`git check-ignore`), since
nobody else would get it, and say that the log reaches the team once the owner commits and pushes it. Commit
nothing yourself.
