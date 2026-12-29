# Setup

Run `/nightshift:setup` in the project you want Nightshift to work on. It prepares the project and
asks at most four questions, so every shift after it runs with your preferences. Run it again at
any time: it shows your current values and changes only what you name.

## What it creates

Setup writes a `.nightshift/` folder in your workspace with the **drafting table** and
**`rules.json`**, your one settings file. A shift gets its folder, with its **punch list**, **parking
lot**, **snag log** and **shift log**, when it starts, and [its `README.md` links them all](shift-lifecycle.md#one-folder). A file you already have is kept exactly as it is,
so a second run is a safe repair.

A new project gets `.nightshift/` inside it, beside the code, unless you [name another
folder](#keep-the-records-in-another-folder) on the defaults screen. A folder that is there already is used
where it is.

Your team can share its project records through Git: the plans, the planning decisions, the shared
rules, each shift's receipts and the filed shifts. Say yes on the defaults screen and Setup copies a
commented `.nightshift/.gitignore` that lets those records in and keeps raw screenshots, private
messages, STOP and each shift's own runtime folder out. It is your file: edit it to share more or less,
and Nightshift follows what Git sees. You decide when to stage, commit and push. Without sharing, the
records stay out of your project's history: when `.nightshift/` sits inside a Git repository, Setup keeps
it out of Git in your copy of the repository, and changes no file of the project.

### Keep the records in another folder

A project's **storage location** is the folder that holds its records. It can have any name, in the project or
outside it. Outside every repository the records stay on your computer alone. `ns records-folder` prints the
storage location in use and what chose it, and changes it:

| Command | What it does |
| --- | --- |
| `ns records-folder move <folder>` | Moves the whole folder to another name or place. Plans, shifts, archives, links and worktrees work from there, and nothing stays behind. |
| `ns records-folder fresh <folder>` | Begins again with an empty storage location. The one used until now stays as it is. |
| `ns records-folder use <folder>` | Takes a folder that holds this project's records already, such as the one a fresh start left. |
| `ns records-folder accept` | Uses the project's own link when it leads outside the project. |

`move` and `fresh` say what they would do, and do it with `--apply`. A name alone is a folder in the project;
`../records/shop` or a whole path is one outside it. A change is refused while a shift, an agent or a watchman
of the project works, and moves nothing onto a folder that is there. Records Git ignores stay ignored under
the new name, and records your team shares stay shared: the rename is there for you to commit. In the app,
**Storage location…** in a project's menu does the same.

Your choice is kept in your own project list and in `.nightshift-link` in the project, and Git sees neither.
To choose the folder for everyone, add `--share-link`: the link then holds a relative path for you to commit,
and each clone finds the records with nothing to set up. Your own list comes before the project's link, and
when the two name different folders, `ns records-folder`, Status and the app say which one is in use.

When the chosen folder is not there, every command says so and names the command that puts it right.
Nightshift never makes a second, empty folder by itself. A link that came through Git and leads outside the
project is used only once you accept it.

### Share the records from a repository of their own

Records can be shared apart from the code, for example when the project's repository is public or
belongs to somebody else. Tell Setup so: it starts a Git repository inside `.nightshift/` with the same
commented `.gitignore`. Then create an empty repository where your team can reach it, add it as the remote,
commit and push:

```bash
git -C .nightshift remote add origin <your team's repository>
git -C .nightshift add -A
git -C .nightshift commit -m "Share the project's records"
git -C .nightshift push -u origin HEAD
```

A teammate clones it into the project's folder as `.nightshift`, or to the place [the project's
link](#keep-the-records-in-another-folder) names. From then on everything works as it does with
records in the project's repository. `ns share` names the repository that holds the records and shows what it shares.

Records written before you share may name your computer: a path of your home folder, or the id of one of your
conversations. Before the first push, `ns share` lists them, and `ns share --clean <file or folder> --apply`
writes the ones you name without it. The app's Sharing section does the same.

Without a remote, a repository inside `.nightshift/` is your private backup and is shared with nobody. Before
you give a backup a remote, look at what it has committed: it leaves out less than a shared one does, and a
push sends its whole history.

## The questions

Setup asks these in order, skips any whose answer is already clear, and never splits one into
several turns.

| # | Question | When it is asked |
| --- | --- | --- |
| 1 | **Work target:** which folder or repositories your shifts change. | Only when it is ambiguous, such as a folder holding [several repositories](repositories.md#choose-the-repositories). |
| 2 | **Checks:** the commands that verify the work. | When there is code to check. Setup detects your stack and proposes its commands. |
| 3 | **Defaults:** every other choice, on one screen. | Always. |
| 4 | **Copy-in files:** ignored files the tests need in a shift worktree, such as `.env.test`. | Only when you turn on shift worktrees. |

### Checks

Setup detects your stack, monorepos included, and proposes the commands that verify it. It says
where each proposal came from, and a stack of your own in the catalog replaces the shipped one.
Answer with:

- **accept** to use the proposed workspace gates,
- **edit** to add, remove or replace commands with your own (any shell command is a valid check), or
- **none** to go without workspace gates.

Each plan writes these commands in the `## Gates` block of its `contract.md`. Edited ones are kept
as the project's own stack in `.nightshift/catalogs/gates/`, where every later plan finds them. Choose
a verification profile on the defaults screen to decide when that block runs. The verification
profile `fast` skips workspace gates. Choose `balanced` to run them before clock-out, or `strict` to run them
before each tick and again before clock-out. Items can still have their own `Verify:` checks.

### Defaults

Every remaining choice is on one screen. Answer **accept all**, or name what to change in the same
reply, such as "worktree yes, 6 hours, deny sudo".

| Setting | Default | What it decides |
| --- | --- | --- |
| Where big decisions are kept | inside | Asked first, as a question. **Inside** keeps the project's big product and architecture decisions with Nightshift's other decisions and creates nothing else. **Outside** keeps them in the project's own repository, as [a decision log](decision-records.md#inside-or-outside) for every person and agent: Setup lists the files it would add and writes them once you agree. Not asked where the project keeps decision records already. |
| Storage location | `.nightshift` | The folder that holds the project's records: a name in the project, or [a place outside it](#keep-the-records-in-another-folder). |
| Share through Git | no | Whether teammates see the plans, decisions, rules, receipts and filed shifts through Git, from the project's repository or [one of their own](#share-the-records-from-a-repository-of-their-own). With `.nightshift/` inside the repository, Setup offers yes. |
| Receipts repo | no | A local-only Git repository inside `.nightshift/`, a private backup, so every punch-list change has history. It is never pushed and never touches your project's history. Not offered with shared records. |
| Shift worktree | no | A shift composed in a conversation also works in its own worktree and branch, as one started from a plan always does, so your checkout and uncommitted edits stay untouched. Setup proposes the install command to run in it, such as `npm ci`. |
| Remove merged Builder worktrees | yes | A Builder's worktree [leaves by itself](agents.md#worktrees-leave-by-themselves) once its work is merged and checked. Its branch and commits stay. |
| Site inspection | hourly | How often the heavier checks run, such as coverage or dead-code scans. Shown only when you kept checks. |
| Verification profile | `fast` | When the checks run: `fast` never, `balanced` once before clock-out, `strict` before every tick and at the end, `custom` on your own cadence. |
| Typical hours | none | The hours a composed shift gets when you name none. |
| Execution | `run-direct` | Whether a composed shift starts at once, or `review-first` shows it for your approval. |
| Tooling policy | `auto-add` | Whether the agent may add standard development tools the project selects, or holds back with `review-missing` or `existing-tools`. |
| Recovery | `host-default` | How a stalled session is revived: under your host's own permissions, or by restoring a recorded Codex sandbox. |
| Elevation | all allowed | `sudo`, containers, global packages, daemons and external logins. Name any to deny. |
| Evidence | check `off`, review `off` | Whether a missing evidence file blocks a tick, what happens when evidence cannot be produced, and whether the agent reviews its own evidence. |

In a plain folder without Git, the screen shows only the lines that apply there: storage location, receipts
repo, typical hours, execution, recovery and evidence.

The same screen also offers what this version brings, one line each: settings added since your
`rules.json` was written, and moving an older `.nightshift/`
layout to the current one, or making the changes a newer version has within it ([Migrate an existing project](migrate.md#migrate-an-existing-project)). Each is applied
only on your yes.

A profile is an entry of the profiles catalog. Every section is optional: a section it leaves out
stays as the project has it. Choose one for the project, or for a plan, in Customize or in the
app's Settings.

## Permissions

An unattended shift cannot answer permission prompts, so you set the host's permissions yourself
before leaving a shift alone. Setup never changes them, and Nightshift adds no restriction beyond
what the host allows unless you set one in `rules.json`.

## Set up from the app

A project on the app's list that is not set up opens a setup screen. In view are the folder for the records,
what the project's folder is and how often the checks run. **More choices** opens the rest: when a composed shift starts, what
happens about missing tooling, the hours a shift lasts, whether each shift gets its own worktree and
whether merged Builders' worktrees leave. Each stands on its shipped value with a line saying what
it decides. Setting up runs `ns setup-project`, the same command a terminal runs. The screen does
not detect the project's checks; a chat with an agent, one click away on the same screen, runs the
full Setup and proposes them.

## The app, the plugin, or later

Setup asks once, for all your projects, how you want to use Nightshift: the app beside the plugin,
the plugin only, or decide later. Choosing [the app](app.md#the-app) starts it only when you say yes, with
`ns ui`; the core the plugin runs already carries it and fetches its screens the first time. Choosing
later is not asked again. `ns experience` prints the choice and `ns experience app|plugin|later`
changes it at any time. Receipts are plain Markdown whichever you choose.

The app's first visit offers a short tour, once. Settings opens it again.

## After setup

Setup ends with a summary: where the state lives, the work target, the checks it wrote, and the
defaults now in `rules.json`. From there, plan in the [plan room](plan-room.md#the-plan-room), or
say "improve this project for 5 hours" and Hunt composes a shift from the catalog and starts it.

Change any setting later with `/nightshift:customize`, by editing `.nightshift/rules.json`, or by
asking in plain words. The hooks read live rules on each tool call. Start records the active
shift's deadline, verification cadence, and tooling policy in its shift policy, so changes to
those defaults take effect when a new policy is written. [Owner knobs](knobs.md#owner-knobs)
lists the rules and shift settings.

---

[The plan room](plan-room.md#the-plan-room) · [Owner knobs](knobs.md#owner-knobs) · [Documentation index](README.md#documentation)
