# Command reference

Choose work with [Shift modes](shift-modes.md#shift-modes), inspect [receipts and token usage](receipts.md#receipts-and-token-usage),
or [archive finished shifts](archive.md#archive-and-continue). The commands below operate those workflows.

| Command | What it does |
| --- | --- |
| **Set up and plan** | |
| `/nightshift:setup` | Asks at most four questions: the gates, then every default on one screen. |
| `/nightshift:plan` | Opens the plan room: explore and design with the agent; nothing is built. |
| `/nightshift:plan-exit` | Leaves the plan room. `/nightshift:start` leaves and starts in one step. |
| `/nightshift:import-issues` | Stages explicitly named GitHub issues as drafts. |
| `/nightshift:customize` | Shows every setting, template and catalog entry on one screen, and changes what you name. |
| **Choose and run the work** | |
| `/nightshift:start` | Works the open items, or resumes a paused shift in place, with no question but the offer of a fresh session in a big conversation. With nothing open, offers your plans and drafts. |
| `/nightshift:hunt` | Composes tonight's shift: pick ready-made shifts, set the hours, add your scope. |
| `/nightshift:quality` | Surveys quality debt; you choose review first or run directly. |
| **While it runs** | |
| `/nightshift:status` | What got done, what got parked, and what got stuck. |
| `/nightshift:features` | The short list of everything Nightshift can do, which your agent reads first when you ask whether or how Nightshift can do something. |
| `/nightshift:doctor` | Diagnoses the workspace: facts, warnings and next actions. Never repairs. Can export a local support bundle, never uploaded. |
| `/nightshift:stop` | Pauses the shift: issues a stop-work order and stands down recovery. Its folder, open boxes and deadline are kept. |
| `/nightshift:open` | Opens [the app](app.md#the-app) at this project, or at a plan you name. Starts no shift. |
| **After the shift** | |
| `/nightshift:archive` | Files a finished shift's whole folder into `.nightshift/archive/<name>/` and carries what it left open to the project. A paused shift stays for Start unless you ask to file it for good. |
| `/nightshift:organize-history` | Organizes the filed records into a short summary in the history index and one detail file per subject under `.nightshift/archive/history/`, connecting every decision, rejected option and open question still in force to the record it came from. Keeps every original. Say it in your own words: which shifts, which topics, how to group them, "older than two months". Running it again over an unchanged history changes nothing. |
| `/nightshift:history-cleanup` | Shows what takes room in the filed shifts and offers their raw data first, the biggest first: what programs printed, event logs, screenshots. It says of each whether it can come back, offers a copy outside the workspace that is checked before anything goes, and removes only what you approve. Asked to condense the written records too, it organizes them as `/nightshift:organize-history` does, then deletes the condensed originals you approve; each deleted path is recorded with the date and where its facts now live, and every other mention of it, as a link or as plain text, is repointed. "Apply directly" deletes without asking first. |
| `/nightshift:sync-to-repo` | Copies chosen records to [pages in your repository](#copy-decisions-to-the-repository), for teammates who do not use Nightshift: the decisions people approved, each with its owner and reason, or what the project's own instructions say. Shows the list first, commits nothing, and refuses when the records are in the repository already. |
| `/nightshift:clean` | Previews the leftovers of temporary files that finished, stopped or filed shifts no longer need, and removes them when you say so. Never touches records, logs, evidence, usage, settings or worktrees; names a worktree a finished shift left for you to review. |
| `/nightshift:reset` | Drops the runtime markers and the deadline; keeps the punch list and history. |
| `/nightshift:purge` | Deletes this project's `.nightshift/`. Does not uninstall the plugin. |

You can also write items in the punch list by hand, one checkbox per task;
[the example punch list](../examples/overnight-webapp.md) shows the anatomy with filled items. You
review the local commits or artifact receipts yourself: push only in repository mode, or forbid
pushing outright with `NIGHTSHIFT_FORBIDDEN_COMMANDS` set to `git push` ([tool rules](knobs.md#tool-rules)).

## Start

With open items in a shift, `/nightshift:start` works them and asks nothing, except that in a big conversation it
first offers to start the shift in a fresh session; a paused shift goes on in its own folder. With none, it offers
your waiting plans and drafts. Before it arms, it runs a preflight that prints one `ok`,
`warn` or `refuse` line per check, and it refuses to arm when something would stall the shift.

[A shift from plan to archive](shift-lifecycle.md#start-and-the-branch-it-works-on) covers the branch, pausing and
deadlines, [Setup](setup.md#setup) explains Setup's questions, [Shift modes](shift-modes.md#shift-modes) gives
copyable Hunt and Quality requests, and [The plan room](plan-room.md#the-plan-room) covers planning.

## Copy decisions to the repository

Teammates who use another tool, or none, cannot see why something was decided, so they decide it again or undo
it. When your team does not share its Nightshift records, `/nightshift:sync-to-repo` copies the ones you choose to
pages everyone can read. It runs only when you run it. Say what and where in your own words, or nothing:

```text
/nightshift:sync-to-repo
/nightshift:sync-to-repo the export and storage decisions, to docs/architecture/decisions.md
```

As shipped, it suggests the big product and architecture decisions and the file `decisions.md` in your `docs/`
folder. You see the list and the place first, and it writes on your yes:

```markdown
Copied from Nightshift, the tool that keeps our decisions. To change one, ask its owner, the person named under its title.

# Decisions

## Exports are streamed row by row

Priya Shah · 2026-11-03

An export is sent while it is read, and is never held whole in memory.

Why: exports reach 2 GB, and the server ran out of memory.

Rejected: a temporary file, since the containers have no disk to write to.
```

**The instructions are yours.** The first sync copies [the shipped ones](../plugins/nightshift/skills/nightshift/references/sync/instructions.md)
to `.nightshift/sync-to-repo.md`. Edit that file to choose what is copied (decisions, plans, receipts), what is worth
copying, the places, and what a page looks like. Each project has its own. What you say when you run the command wins
for that time; say "from now on" to have it written into the file.

These rules hold whatever the instructions say:

- **Only what somebody approved** is copied. It names what it leaves out, and asks when the records do not say who
  decided.
- **Nothing private** is copied: no password or token, email address, path of your computer, conversation id or private
  note.
- **A teammate's edit is never overwritten in silence.** You see it and choose what stays. Entries whose record did not
  change keep their words, and with nothing new the page stays as it is.
- **Your records stay the only source.** An edit of the page changes no decision, and planning and shifts never take a
  decision from it.
- **It commits nothing** and adds nothing to AGENTS.md, CLAUDE.md or a pull request template.

It refuses to start when the records are in the repository already, since the team can read them there.
To give the team the records themselves, [share them through Git](setup.md#what-it-creates).

## Terminal controls

These run from any terminal, with no model and no tokens, in the folder that holds `.nightshift/`
(or pass `--project <path>`).

`ns` is the launcher in the installed plugin, `runtime/ns`. Give your terminal the name once, in your shell's
profile; this one always runs the copy your agent updated last:

```sh
alias ns='"$(ls -td ~/.claude/plugins/cache/*/nightshift/*/runtime/ns | head -1)"'
```

For Codex or Cursor, write `~/.codex` or `~/.cursor` in place of `~/.claude`; Antigravity keeps one copy, at
`~/.gemini/config/plugins/nightshift/runtime/ns`. On native Windows, `runtime\windows\ns.ps1`
takes the same verbs.

A command typed in a terminal answers for the agent that installed the copy, so there is nothing else to set.
Where your shell exports a variable another agent is known by, such as `CODEX_HOME`, put
`NIGHTSHIFT_HOST=claude`, or the agent you mean, before the command.

| Command | What it does |
| --- | --- |
| `ns stop-shift [--shift <name>]` | Records a stop-work order and stands down recovery for the selected shift, which is then paused. A session at work honors the order at its next stop attempt; with none at work, the shift is off at once. Open items and the deadline are kept. With an agent's name, as `ns status` prints it, ends that agent alone. |
| `ns extend --hours <n>\|--until <time> [--shift <name>]` | Moves an armed shift's deadline later, when you asked for it. Prints the new and the old time. [Which messages count](shift-lifecycle.md#which-messages-count). |
| `ns set-rule <rule> <value>\|--unset --scope shift\|plan\|project [--shift <name>\|--plan <name>]` | Sets one rule for this shift, for a plan that waits, or for the project, [where it counts](knobs.md#where-a-setting-counts). While a shift is armed, only at your request, except for a plan. |
| `ns reset-shift [--shift <name>]` | Drops the runtime markers, the deadline and a leftover STOP. Keeps the punch list, the history, and what open items have already spent. |
| `ns purge-workspace --confirm-path <path of the storage location>` | Resets every shift, then deletes this project's storage location, usually `.nightshift/`, with the worktrees in it. Git branches stay. Does not uninstall the plugin. |
| `ns plan-new --name <name> [--contract <key>] [--item-template <key>] [--profile <key>]` | Starts a plan file on a contract from the plan-contracts catalog, with no checks; its items take a plan item template from the plan-items catalog. Each left out is the pick of the profile the plan names, else the one in use. `--profile` names the plan's own profile from the profiles catalog. Keeps a plan that already has the name. |
| `ns plan-settings --plan <name> [--questions <words>] [--checks <words>] [--length <words>] [--profile <key>]` | Prints, or sets, how a waiting plan's shift works: what happens to a question only you can answer, when its checks run, how long it lasts, and the profile whose sections the plan takes. A section the profile leaves out stays as the project has it. Kept in the plan's own `rules.json`, never in its text; `project` takes the plan's own choice off. |
| `ns plan-item <id> --from <plan> --to <plan> [--copy]` | Moves one item from one plan into another. The id is the `<!-- id: ... -->` comment beside the item's box, and the end of its file's name. The item lands after the target plan's last one. A target plan that does not exist is created the same way `plan-new` starts one. `--copy` leaves the source and gives the new block a fresh id. A ticked item stays until it is unticked. A name that is a live shift's punch list stays until that shift is stopped. Prints `moved <id> <path>` or `copied <id> <new-id> <path>`. |
| `ns plan rename\|duplicate <plan> --to <name>` | Renames a waiting plan, which keeps its identity, its record, its links and the schedules that start it, or makes a second one with the same contract, checks and items. |
| `ns plan delete <plan> [--drafts]` | Deletes a waiting plan with its record. `--drafts` first keeps each open item as a draft. Refused while a schedule starts it. |
| `ns plan-exit` | Leaves the plan room. |
| `ns plan-record --plan <name> [--action proposed\|approved\|reviewed] [--by <name>]` | Prints who proposed, approved, started and reviewed a plan, and at which revision; with `--action`, adds one line under your name, or `--by`, at the plan's current revision. The record gates nothing. |
| `ns decide <id> approve\|reject\|answer\|follow-up\|later\|ignore [--by <name>] [--note <text>] [--plan <name>] [--draft] [--submission <id>]` | Records an answer on one parked decision and rebuilds the pages that list it. `answer` gives an answer in words. `follow-up` adds one open item to the named plan, creating the plan when it is missing, and links the item and the decision to each other. With `--submission`, the first answer is the answer and the same submission sent again changes nothing. `later` puts the question into a draft and leaves the default in force. The person's note goes into that item or draft. Rejecting a decision of a finished shift takes `--plan` or `--draft` for the correction; without either, the reject is recorded and one line asks where it goes. While the shift still runs, reject is sent to it and asks nothing. A decision filed with its shift takes an answer too, once it has [a file of its own](migrate.md#decisions-in-old-lists). |
| `ns decide <id> label [--priority <name>] [--tags <name>,<name>]` | Sets a decision's priority or its tags, answered or not. An empty value takes them off. |
| `ns draft list\|show\|new\|set\|plan\|drop\|already-done\|not-needed\|reopen` | Known work for a later shift, one file per draft or idea. `new` and `set` take a title, a body, a priority, tags and the drafts it waits for. `plan <id>,<id> --plan <name>` puts drafts into a plan, started when it is missing, and links both ways. `drop` keeps the file with its reason, and `reopen` puts it back. `already-done <id>` and `not-needed <id>` close a draft that came from an archived shift: it moves into that shift's folder, and the shift's item says how it was closed. |
| `ns snag list\|close\|draft` | The findings still open in the snag logs of every live shift and of the project. `close <id> --as <disposition> --note <text>` writes the disposition at the end of its bullet. `draft <id>` keeps it for later as a draft and links the two. |
| `ns decide <id> wait [--seconds <n>]` | Returns once the decision is answered, printing the answer, or after the seconds named. |
| `ns review comment\|reply\|accept\|send-back\|show --shift <name> --item <id> …` | Works an item's review record beside its receipt: a comment (`--kind note\|question\|request --on <section> --text <text>`), the agent's reply (`--comment <id> --text <text> [--commit <sha>]`), an acceptance, or sending the item back (`--reason <text> [--to next\|plan\|now] [--plan <name>] [--place <n>]`), which opens a linked revision carrying the reason as an added done criterion. The receipt itself is never changed. |
| `ns review finding\|finish\|set-aside --item <id> …` | A Reviewer's part of the shift: it records a problem (`--what <text> [--serious]`) and gives its verdict with `finish`. The Coordinator lets a finding stand with `set-aside --finding <n> --why <reason>`. |
| `ns integrate --item <id> [--repository <name>] [--without-review <reason>] [--commits-of <id>]` | Merges a Builder's finished work into the shift. Where the plan asks for a review, a verdict must stand on the work as it is and no finding may be open, also for work merged by hand and for what the Coordinator built. `--commits-of` names the other item that later commits to the reviewed files belong to. A refusal names what is missing and the command that moves it on. |
| `ns catalog folder\|move\|copy\|new\|save\|hide\|show\|delete\|use --key <key> [--catalog <name>] [--for team\|me] …` | Shapes a catalog's own folders: the team's in the project (`--for team`, the default) or yours for every project (`--for me`). Makes and moves folders, moves an entry, copies the entry in force to change it, starts one from the template, saves a text after checking it, hides an entry or shows it again, deletes your own, and puts a shift entry's ready item into a plan. The shipped catalog is never written. |
| `ns templates [--setting <name>] [--json]` | Lists each template of your own that a setting names: whether the built-in file it was made from has changed since, and the lines that differ. Your file is never changed; `--seen --setting <name>` says you have compared the two, and renews only the line that names the version. |
| `ns history-rules [--shift <name>] [--json]`, `ns history-rules save --from <file>`, or `ns history-rules reset` | Prints the rules in use for what the condensed history keeps, built-in or yours, in full, with your extra rules after them. The first line names them all, as a clean-up's report does. `save` makes or changes the project's own copy, and `reset` goes back to the built-in rules. They never approve a deletion. |
| `ns history-rules save-extra --from <file>`, or `ns history-rules remove-extra` | Saves the project's extra rules, all of them, or takes them away. They are followed on top of the rules in use, which stay as they are, and win where the two disagree. |
| `ns recall [--shift <name>] --find "<words>" [--max <n>] [--around <chars>]` | Prints up to n short excerpts of the shift's own earlier session around the words, where the computer that ran it still keeps that session, and writes nothing. A shift with none prints `unavailable`; a shift never needs it to carry on. |
| `ns ask-owner [--shift <name>] [--mode default\|ask] [--wait <minutes>] [--on-timeout default\|defer\|wait] [--unset <key>]` | Prints how the owner is asked about a parked decision and where each value comes from, after any change named. A change goes to the shared rules file, or with `--shift` to that shift's own. |
| `ns agents [--role coordinator\|builder\|reviewer] [--host <host>] [--model <name>] [--effort <level>]` | Prints the Coordinator, Builder and Reviewer defaults, and with `--role` sets the host, model or effort you name. A flag you leave out keeps its value, including that role's fallback and wait. An empty value clears the field. A host is one `ns hosts` lists, and an effort needs a model. A Builder and a Reviewer can also be a custom agent, which takes no model or effort. A model the host did not list when it was last asked is taken and said to be unlisted; an effort its listed model does not take is refused with the ones it takes. Refused while a shift is armed. |
| `ns agents (--plan <name>\|--shift <name>) --item <id> [--builder <spec>] [--review <spec>] [--fallback <spec>]` | Prints one item's Builder, Review and Fallback lines, and with a spec writes that line. A spec is `none` for Review, or `<host>`, `<host> model <name>`, or `<host> model <name> effort <level>`. Fallback entries are separated by `;`. After the host or alone, `as "<Name>" (<id>)` or `as no character` chooses a [character](characters.md#in-a-shift), and `with` and `without <source>/<key>` switch skills for that assignment. An empty spec removes the line. These are the lines a shift reads. [Agents and competitions](agents.md#say-who-works) explains them. |
| `ns agents --plan <name> [--coordinator <spec>] [--builders "<words>"] [--builder <spec>] [--review <spec>] [--fallback <spec>]` | Prints who works a waiting plan's shift and who works every item that names nobody, and with a flag writes that line. `--builders` takes `at most 3 at once: 2 × claude; 1 × codex`. |
| `ns start-shift (--plan <name>\|--shift <name>) [--host <host>] [--background] [--no-offer] [--branch <name>\|--branch-instruction <text>] [--hours <n>\|--until <time>] [--settings <name>] [--model <name>] [--effort <level>]` | Starts a waiting plan as a shift of its own, in its own folder and git worktree, or resumes a paused one in place (`--shift` names its folder). Without `--host` it starts on the agent the plan's `Main:` line names. With `--background`, a headless agent and the shift's watchman work it while your conversation stays free, and `--model` and `--effort` are that agent's; without it, Start continues in the conversation already open. When that conversation is above [`shift.freshSessionAboveTokens`](knobs.md#shift-handoff-and-archive), it first stops with status 3 and prints the choice of a fresh session, in a new chat where no worker of the agent can be started or one would stop at its first prompt, as Codex's own worker may, and what to add to the command for each answer; a new chat adds nothing to the command: you run Start there. For an agent of another host that cannot be started there it refuses the start instead. `--no-offer` goes on without that. `--branch` names the branch: your current one, an existing work branch, or a new one from the remote's default branch. Left out, the Coordinator names it, following `--branch-instruction` when you give one. `--hours`, from now, or `--until` sets when the shift ends. With `--settings <name>`, the shift reads your settings file of that name in `.nightshift/settings/` over the team's rules. Running it again finishes a start that stopped part way and never starts a second agent. |
| `ns name-branch --name <name>` | The Coordinator's: gives the shift's branch its name before the first commit, when Start left that to it. Also records the name of a branch somebody renamed with Git. |
| `ns hosts [--json] [<agent>]` | Prints every supported host, in name order, or only the one named: whether its CLI is installed, its version, whether it is signed in where the CLI can say so, its provider connections, what it has of Nightshift, what it offers, and the model ids of its default connection, with the full name behind a short one. `--json` prints every connection with its models. Custom agents follow the hosts, and one is named alone like a host. Writes nothing and reads no key. A probe that has not finished in ten seconds is ended. |
| `ns projects` | Lists the person's Nightshift projects, one absolute path per line, from the per-user folder (`$XDG_CONFIG_HOME/nightshift/projects.md`, or `$HOME/.config/nightshift/projects.md`; `$env:APPDATA\nightshift\projects.md` on Windows). |
| `ns projects add [--own] [folder]` | Adds a folder. With no folder, adds the project this command runs in. Setup and a shift already add their project once; a second add changes nothing. A folder whose `.nightshift-link` names a project is that project, so it adds that one. A folder inside a project that has records is not added, and the answer names the project; `--own` adds it as a project of its own. |
| `ns projects remove <folder>` | Removes the project the folder is, with every other listed folder whose link names it. A path whose folder is gone stays listed as missing until this removes it. |
| `ns projects found` | Lists the Nightshift projects Claude Code, Codex and Cursor have worked in that the list does not hold yet, one path per line. It reads those agents' own records of the folders they ran in, never the whole disk, and leaves out a folder only Nightshift's own background agents ran in. |
| `ns projects import` | Adds every project `ns projects found` lists, printing `added` and the path for each. |
| `ns character [--shift <name>]` | Prints who the agent that asks acts as in its shift: its role, its character's text and its skills by key. `skill <source>/<key> [<file>]` prints a skill's instructions, or one of its files, when that skill is on for the agent's own assignment. `list [--plan <name>]` prints every agent the punch list names with its model, character and skills, and what stands in its way. See [Characters and skills](characters.md#in-a-shift). |
| `ns character all\|show\|new\|change\|retire\|restore` | Your own characters, the ones the app's Characters page shows. `all` prints them with your libraries and the skills a character can have, `show <id>` one with its text, and `new --name <name>` makes one. `change <id>` sets what you name and leaves the rest: `--name`, `--mark`, `--text`, `--agents "claude model opus, cursor"` and `--skills "with personal/charts without personal/pdf"`. `retire <id>` takes one out of new work and `restore <id>` brings it back. |
| `ns character library add --name <name> --path <folder>` | Offers the skills in a folder, by its full path; `library remove <id>` forgets the folder and leaves it alone. [Skills](characters.md#skills). |
| `ns start-agent --item <id> [--host <host>] [--shift <name>] [--review] [--model <name>] [--effort <level>]` | Hands one open item of a running shift to a Builder, a headless agent on that host with a worktree of its own. `--review` starts a Reviewer instead: it reads the work where it is, records what it finds and its verdict, and does not edit. `--follow-up <text>` sends a Builder that has ended, or a replacement, back to the same worktree with what to do. What the command omits, the host included, comes from the item's line, then its character's preferred model, then `agents.builder`, or `agents.reviewer` when `--review` is set, whose model is used only on that entry's own host. Starting it again for an item whose Builder has ended resumes that Builder in its own worktree and keeps its commits and uncommitted files. A Builder that is still running is refused. |
| `ns wait-agents [--shift <name>]` | Waits until an agent of the shift finishes, fails or goes quiet, and says which. The Coordinator runs it as a background command, so its turn can end meanwhile. |
| `ns release-worktrees [--shift <name>] [--check]`, `ns release-worktrees --worktree <path> [--losing <approval>]` | Removes the Builders' worktrees the shift needs no more, and says why each other one stays. Nightshift does this by itself; run it after putting right what kept one. `--check` changes nothing. `--worktree` takes one away. For one [an archived shift left](agents.md#what-archiving-leaves), it names each file that would be lost and the `--losing` that agrees to it. [Worktrees leave by themselves](agents.md#worktrees-leave-by-themselves). |
| `ns competition set\|start\|show\|vote\|count\|judge\|account --item <id> [--shift <name>] …` | Several candidates for one item. `set --judge <who> --judging <how>` writes who judges and how, until the first ballot; in a waiting plan, `--candidates "3, one after the other"` and `--candidate 2=<who>` write the candidates, and `--candidates none` takes the competition off. `start` starts a Builder for each candidate the item's `Candidates:` line names, in its own worktree, at the item's pace; `--judges` starts the Judges once every Builder has ended, and `--without <n,n> --why <text>` goes on without a candidate that cannot start. `show` lists each candidate, each Judge, every ballot and the count. `vote` records a Judge's ballot, `count` counts them, and `judge --candidate <n> [--with <n,n>] --why <text>` records the Coordinator's or your verdict. It merges nothing. [Competitions](agents.md#competitions). |
| `ns start-agent --item <id> --custom <name> [--shift <name>] [--review]` | Hands the item to the custom agent named under `agents.custom`; `--host <name>` takes it too. The command in that entry is the whole launch. |
| `ns start-preflight` | Prints the checks Start runs before it arms. |
| `ns sample-projects --add DIR` | Fills an empty folder with six invented projects for trying the app: one with ten decisions waiting, one with a plan ready to start, and one that needs a repair. It never writes over anything. |
| `ns shift-estimate --items 5` | Estimates time and tokens per item from your past receipts, with a suggested deadline and budget. Needs at least three readings. |
| `ns records-folder [--json]` | Prints the project's storage location, the folder its records are in, and what chose it: your own project list, the project's link, or neither. |
| `ns records-folder move\|fresh <folder> [--apply] [--share-link]`, `ns records-folder use <folder> [--share-link]`, or `ns records-folder accept` | [Changes the storage location](setup.md#keep-the-records-in-another-folder): moves the records to another name or place, begins with a new empty one, or takes one into use that holds records already. Prints what it would do until `--apply`; `use` acts at once. `--share-link` names the folder for everyone who has the project. `accept` uses the project's own link when it leads outside. |
| `ns link-workspace --host-root <path> --workspace <path>` | Points a task folder at the workspace that already holds the records. |
| `ns work-mode` | Prints the work mode Setup offers for the project: `repository` when it is a Git repository or one immediate non-hidden child is, `workspace` when it holds several, otherwise `artifact`. Exits 2 on a disposable scratch path. Writes nothing. |
| `ns work-target --path <folder> [--mode repository\|artifact]`, or `--mode workspace --repository <path> …` | Records the folder shifts work in and its mode (default `repository`), then prints `work-target <path> mode <mode>`. In repository mode the record is the top of the Git repository that holds the folder. In workspace mode it is the [several repositories](repositories.md#choose-the-repositories) you name. Exits 2 on a disposable scratch path. |
| `ns export-support` | Writes a local support bundle, with known sensitive fields left out. Never uploaded. |
| `ns archive-receipts [--shift <name>] [--carry-forward [--close <item>=already-done\|not-needed]...]` | Files one finished shift's whole folder into the archive. A paused shift is left as it is, unless `--carry-forward` files it for good; `--close` closes an unfinished item instead of making it a draft. Exits 4, with the command that goes on, when anything is still where it was. `--index-missing` files nothing: it gives every filed folder that has no entry in the history index one, written from its records. |
| `ns repair archive [--shift <name>] [--check]` | Finishes a filing that was started and cut short, and files the [older planning records](migrate.md#older-planning-records) that belong to a finished shift. Keeps both sides of a record that differs. `--check` prints what is left alone. It starts no archive, applies no retention, and is refused while the shift is armed or a process holds its lease. |
| `ns repair archive --file <record> --shift <name>` | Files one older planning record with the shift you or the agent read it is of. |
| `ns repair record --file <path>` | For a record that cannot be read, or is gone. Keeps the bytes that are there beside the file, then puts the record back from the last commit that touched it or the version Git has staged, when those leave no doubt. Copies that disagree are written beside the file as candidates and nothing is put back. Exits 3 when the choice is yours. |
| `ns repair hooks --host <host>` | Installs the plugin into that host, or updates the copy it has, with the host's own commands, so its hooks load. |
| `ns doctor [--json]` | Prints the diagnosis `/nightshift:doctor` shows, and writes nothing. `--json` prints it as findings: each is `works`, `attention` or `broken`, names its area, says what to do, and carries the `ns` command that makes the fix where one does. |
| `ns setup-project --project <folder> [--records-folder <folder>] [--mode repository\|artifact\|workspace] [--repository <path> …] [--verificationProfile fast\|balanced\|strict\|custom] [--hours <n>\|null] [--execution review-first\|run-direct] [--toolingPolicy existing-tools\|review-missing\|auto-add] [--worktree yes\|no] [--autoRemoveMergedWorktrees yes\|no]` | Sets a project up in one step with the shipped value for every choice not named: the state folder, the rules file from its template, the work target and mode, and the composition defaults. It never writes over a file that is there, and it leaves the checks for Setup or for you. A choice that is not one is refused before anything is written. |
| `ns experience [app\|plugin\|later]` | Prints how you chose to use Nightshift, or records it: the app beside the plugin, the plugin only, or decide later. Setup asks once while nothing is recorded. It installs nothing. |
| `ns time-states [--shift <name>]` | Shows where a shift's time went: every stretch of every item's agents as working, usage limit, owner stop, interrupted, blocked or no activity recorded, with the wall-clock and agent totals of each. Reads the shift's event logs and, for earlier shifts, their pauses, resumes and watchman lines. Writes nothing. |
| `ns computer-use [--shift <name> \| --project-total] [--json]` | Prints what a shift [uses of the computer](app.md#what-a-shift-uses-of-the-computer): its memory, processor, disk and agents at work now, the highest of each, and the time the samples cover. A finished shift is named by its name or its id in the app. `--json` prints every sample. `--project-total` prints the whole project instead: its running shifts together, the disk of its records and worktrees as last measured, and each shift's highest figures. |
| `ns person [--name <name>] [--computer <name>]` | Prints the name your records carry, the name you give the computer and the Git name used while you set none, or changes the first two. Decisions, reviews, plan records, shift starts and unsigned actions take them, and read `Ada (laptop)`; Usage and the filters count the person alone. Both are yours for every project and live in your user folder, never in a project. A signing key keeps the name it was registered under. |
| `ns verify [--alerts] [--json]` | Checks every attributed action in the workspace's and each shift's event streams, and each plan record line, against the key roster and your own trust store: unsigned, unknown, invalid, revoked, verified, disputed or stale, with the reason, the introducing commit and pull request when Git knows them, conflicting approvals, and the agent's authority weighed apart from the signature. `--alerts` lists only claims in your name that do not verify as yours. Exits 3 while an action the rules' `signing.require` names does not verify. Writes nothing and never claims the clone holds every revocation. |
| `ns sign --action <key> --target <id> --outcome <text> [--role <role>] [--shift <name>]` | Records an action bound to the current revision of the record it names (`plan:`, `item:`, `file:` or `action:`), as one line of the writer's own event stream. Your device key signs only after you type yes in a terminal; `--agent-session` signs with a key granted to that session, within its grant, and an agent the app started signs as its conversation without it; `--unsigned` records it unsigned, refused for an action `signing.require` names. A retry with the same `--action-id` records nothing twice. |
| `ns dispute <actionId> --reason <text>` | Records a dispute of an action as a new action signed with your key, after you confirm in a terminal; the original stays. |
| `ns keys [register\|endorse\|revoke\|rotate\|trust\|grant ...] [--json]` | Lists the roster's keys with your trust in each, or changes them after you confirm in a terminal: register a device key, vouch for another of your keys, revoke a lost one from another device, rotate, record a fingerprint you compared out of band, or grant an agent session a key scoped to named actions until a set time. Private keys stay in the keychain or a file only you can read in your user folder. |
| `ns files [--json]` | Lists every file and folder the workspace's layout names with its lifecycle (temporary, operational, historical, derived or personal), its writer, its path, whether it is present, what proves it kept and when Cleaner may take a leftover of it. Writes nothing. |
| `ns clean [--shift <name>] [--apply] [--json]` | Lists the leftovers of temporary files whose release now holds, each with its size and reason, what it skips and why, and worktrees a finished shift left; writes nothing. `--apply` checks each again under the site lock, removes it only when it is the same file and still takeable, and records the pass in each covered shift's log. The rules file's `cleanup` block sets exclusions, releases taken, days kept, and an automatic sweep after completion or archive. |
| `ns retain-history [--condensed \| --raw \| --logs] [--shift <folder>] [--links] [--json] [--apply --approve <fingerprint>:<path> ...] [--export <dir>] [--restore <archive>]` | Previews history retention, writing nothing: storage by category, each candidate the rules file's `retention` block expires with its rule, reason, size, linking records, Git tracking and whether it can come back, and each protected item with why. With `--raw` the candidates are the raw data inside the filed shifts, the biggest first, under a list of what takes room; no written record is among them. With `--logs` the candidates are the runtime logs of the filed shifts: what the agents' programs printed, the event logs and the watchman's logs; evidence and every written record stay. With `--condensed` the candidates are the filed shifts the condensed history has a delivery summary of, whatever the policies say; one whose summary leaves out a completed item is kept and the item named. `--shift` limits the preview, the apply and the export to that one archive folder, named as the folder, not as a path. `--apply` removes only the approved candidates, each checked again under the site lock, while no shift is armed, and records every removal and skip in the archive's retention log. `--export` writes a verified `.tar.gz` with a SHA-256 manifest first; `--restore` puts one back. Never runs `git rm` or rewrites history. |
| `ns share [--set <category\|path>=shared\|personal ...] [--clean <path> ...] [--apply] [--json]` | Names the repository that holds the records, the project's or `.nightshift/`'s own when that has a remote, and shows what it shares: each category (plans, decisions, receipts, evidence, events, catalogs, rules) and path, its actual files, whether Git tracks, ignores or does not know it, links others cannot follow, secrets, keys, sessions, runtime state or databases that would be shared, and records that name this computer by a path or a conversation's id. `--set` previews a change; `--apply` rewrites only Nightshift's own block of `.nightshift/.gitignore`, keeps the owner's lines, and lists tracked files the index now holds unexpectedly. Never stages, untracks, commits, pushes or changes a remote. It also lists the shared rules, plans and catalogs others changed since your last start; a start names the ones it follows and goes on. `--clean` previews writing the named files, or a folder's, without what names this computer, and writes them on `--apply`. |
| `ns conversation <label> [--json]` | Prints how to open the conversation a shared record names by its label: the agent's own command, then its links. Only the computer that ran the conversation knows it. Opens nothing. |
| `ns room [--init-git] [--promote <path> [--apply]] [--json]` | Names the person's room outside the repository. `--init-git` gives it its own local Git history; `--promote` previews copying a personal record into the shared tree with what it links to and anything sensitive, and copies it on `--apply` without staging. |
| `ns plan-write --plan <name> --revision <rev> --from <file>` | Replaces a waiting plan's text with the file's, only while the plan is still at that revision, under the site lock; otherwise prints the plan's current revision and writes nothing. |
| `ns migrate-state [--apply]` | Previews, then makes, the move of an earlier version's project to the current folders. In a project that is there already, it mends links that still name the earlier folders. Each decision that the list of a filed shift holds as an entry gets [a file of its own](migrate.md#decisions-in-old-lists). Settings that an earlier version filed without their shift [go back to it](migrate.md#settings-filed-without-their-shift). See [Migrate an existing project](migrate.md#migrate-an-existing-project). |
| `ns migrate-state --move <record> --to <place> [--apply]` | Previews, then makes, the move of a record that the migration [could not place](migrate.md#what-the-migration-leaves) into the folder of its shift, with every link to it. Repeats for several moves. |
| `ns ui [--project <folder>] [--plan <name>]` | Opens [the app](app.md#open-it) at your projects, at the one you name, or at a waiting plan. One app serves all your projects. |
| `ns pages` | Rebuilds the pages that are views of the records, and puts in order a plan or live shift you edited by hand: each item's file takes the name its place, title and id give it, and the links between the items, the contract and the home page follow. The history index gets a table of one row per filed shift, newest first, and each filed shift's receipts index links to that page. A missing field reads unavailable. The history entries stay as written. Each shift's parking lot becomes a table of its decision files: a bullet below the `---` line becomes a decision file, and any other text there stays. Notices, a watchman revival or a stop at a usage limit, are listed under Information on that page. `.nightshift/decisions.md` lists every decision of the project. |
| `ns send-message --shift <name> --text "<text>"` | Sends a running shift a question or an answer. Its Coordinator sees it at its next tool call and replies in the shift's messages file, which the command prints. Without `--text`, reads the message from stdin. |

Use `stop-shift --shift <name>` to target a named shift. With several shifts and no selection, the
command lists their names without stopping any. `NIGHTSHIFT_SHIFT=<name>` selects one for every command of a
terminal. A stop-work order can be written by hand too: it is a file named `STOP` in the shift's folder, and
`ns path stop` prints where. It takes effect at the agent's next stop attempt.

When a shift is not where you expect, run `/nightshift:doctor`, then follow
[Troubleshooting](troubleshooting.md#troubleshooting). Doctor reports; it never repairs. The
repairs it names are the `ns repair` commands above, run when you ask for one.

### Models, effort and which hosts are installed

`--model` and `--effort` are the common spelling on `ns start-shift` and `ns start-agent`. Each host
puts them on its own command line. Claude Code and Antigravity take `--model` and `--effort`. Codex
takes `-m` and `-c model_reasoning_effort=<level>`. Cursor takes one `--model`. An effort is joined
onto that id (`<model>-<effort>`) unless the id already carries the same effort; an effort with no
model is refused, and a model id that already carries a different effort is refused. A name is one
word of at most 120 characters. Arguments after `--` are passed to that CLI as written, just before
its prompt, and they win: a model or effort they already set is not passed a second time. On
Cursor, a model in those arguments also drops the effort, so the id you pass is the one the CLI
receives.

`ns hosts` prints one block per host. `installed` is `yes` or `not installed`. `signed-in` is
`yes`, `no`, or `unknown` where the CLI cannot say. Each fact is found on its own: a CLI stays
installed whatever Nightshift copy the host holds.

A `connection <id> <kind>` line is one way the host reaches a provider. Every host has `sign-in`,
its own sign-in; a host that reads an API key has `api-key`; a connection you added is `custom`.
`default` marks the connection a launch that names none runs on. A host, a connection, a model and
an effort are four separate choices, written `<host>` or `<host>/<connection>`, then
`model <id>` and `effort <level>`; a record that names only a host and a model runs on the host's
default connection.

`plugin` is what the host has of Nightshift: `installed` with the version, `skills-only` for
skills without hooks or runtime, `unusable` for a copy whose runtime cannot run, `absent` when the
host's own record holds none, and `unknown` when that record cannot be read. `offers` lists what
the host can do: `chat` for a conversation with the app, `worker` for an unattended shift a
watchman supervises, `schedule` for a scheduled entry of the operating system.

Each model of the default connection is a `model <id>` line, the ones the CLI lists first and the
ones you added by hand after them, and `model <id> default` marks the CLI's own default. A line that
ends in `full-name <name>` gives the model behind a short id, such as the versioned model `opus`
stands for; a model named either way counts as listed, at the same effort levels. Claude
Code's CLI has no command that lists models, so its models are read from the CLI's answer to an
initialize request, aliases first, without sending a prompt. A host with no models, listed or
added, is a single `model default` line, and a launch then passes no model flag. A host that is not
installed leaves `version`, `signed-in` and `model` empty. Custom agents come after the hosts:

```text
custom local
command my-agent
installed yes
```

`command` is the template's first word. `installed` is whether that program is on `PATH`. The
model ids and the custom names are yours; `local` and `my-agent` above are the shape, not a
shipped agent. [Owner knobs](knobs.md#agents) is the `agents` block those commands read.

## Permissions

An unattended shift cannot click Allow, so set the host's permissions before you start. Setup never
changes them, and recovery never adds bypass flags: `recovery.launchScope` decides whether a revived
session uses your host's defaults or a recorded Codex sandbox. Nightshift's guards stay active
within whatever the host allows.

On Codex, unattended execution is `-a never` and the sandbox is a separate choice. Codex's
`workspace-write` sandbox protects `.git`; with `--add-dir .git` a contract that commits runs
under it, and anything outside the project, the network included, is refused. `-s
danger-full-access` lifts the sandbox. The owner-defined Nightshift guards remain active in
either sandbox mode.

## Start at a fixed time

```text
/nightshift:schedule
```

It checks the things that would otherwise surprise you at 4am — that work is actually queued in the
punch list, that permissions won't stall a headless start, that nothing is registered twice — then
prints the launchd plist (macOS), crontab or systemd entry (Linux), or Task Scheduler XML (native
Windows) for this project and the one command that installs it. **It registers nothing itself.**

Two things it will tell you, worth knowing in advance: **the items must be in the punch list before
the scheduled time**, because a start works the list it finds and promotes nothing, and with several shifts in the project you name one
with `NIGHTSHIFT_SHIFT=<name>` when you print the entry; and **a sleeping
machine runs nothing** — launchd defers a missed job to the next wake, cron loses it, and only
`pmset repeat wakeorpoweron` makes a Mac wake for it.

### When you have no credit left

The moment you most want to schedule a shift is often the moment your quota is gone — and then no
slash command works, because a command is read by the model. The generator underneath is plain
shell that spends no tokens and needs no session:

| [Command](#terminal-controls) | What it does |
| --- | --- |
| `ns schedule --preflight` | Checks both hosts. Writes nothing. |
| `ns schedule --at 04:05` | Prints the config and the command that installs it. |
| `ns schedule --at 04:05` with Codex as the schedule default | The same entry, run by Codex inside the project: it edits, tests and commits there and never asks for an approval. |
| `ns schedule --at 04:05 --access full` | A Codex entry without the sandbox. `schedule.codexAccess` in `rules.json` sets the default. |
| `ns schedule --at 04:05 --target systemd` | Prints a user `.service` and `.timer`. Never runs `systemctl`. |
| `ns schedule --list` | Shows what is already registered for this project. |
| `ns schedule --remove` | Prints the command that unregisters it. |

Keep the bundled runtime and libraries together. It refuses a second entry for a project
that already has one, and identifies projects by path rather than folder name, so two checkouts
called `api` never collide. It cannot queue your work for you, though — that part has to be in the
punch list already. Preflight also fails when the work mode is unset or the work target cannot be
read, because a scheduled start would refuse to arm.

Native Windows uses the token-free PowerShell generator:

```powershell
ns.ps1 schedule --project . --preflight
ns.ps1 schedule --project . --at 04:05
ns.ps1 schedule --project . --at 04:05 --access full
ns.ps1 schedule --project . --list
ns.ps1 schedule --project . --remove
```

It emits a current-user Task Scheduler definition with overlap prevention and `StartWhenAvailable`.
It does not wake the machine or run after logout as a stored-credential account; see
[Native Windows](windows.md#native-windows).

### Schedule records

`add`, `list`, `show`, `change`, `pause`, `resume` and `remove` write and read a schedule as a
Markdown record. They start nothing and register nothing. `--at`, `--list`, `--remove` and
`--preflight` are unchanged, and on Windows `ns.ps1 schedule` takes the same verbs and flags.

A project schedule is one file in that project's `.nightshift/schedules/`. A person-wide schedule
is one file in the per-user Nightshift folder, under `schedules/`. Each run is a file under
`schedules/starts/<schedule-id>/`, with when it started and ended, how it ended, and the time and
tokens it used. A plan's run names the shift it began, a prompt's the conversation. A missed time
is a run whose outcome is `missed`.

```text
ns schedule add --name Morning --cadence daily --time 04:05 --prompt "Review open pull requests"
ns schedule add --scope person --name Standup --cadence weekly --weekdays mon,fri --time 09:00 --plan "Quality week"
ns schedule list
ns schedule show ID
ns schedule change ID --time 05:15
ns schedule pause ID --until 2026-12-31
ns schedule resume ID
ns schedule add --schedule ID --outcome missed --started 2026-12-06T00:00:00Z
ns schedule list --schedule ID
ns schedule show --start RUN-ID
ns schedule remove ID
```

`--cadence` is `minutes`, `hours`, `daily`, `weekly`, `monthly` or `once`. Pass `--every` for an
interval, `--time` for a clock time, `--weekdays` for a weekly schedule, `--monthday` for a monthly
one, and `--date` for one that runs once. A time is local unless `--timezone` names a zone. Pass
`--prompt` or `--plan`, not both. A prompt may also carry `--skill` and `--context`. `--scope person`
stores the schedule for the person, and `--projects` on that schedule names the projects it may
touch. `--overlap` is `skip` (the default) or `queue`. `--missed` is `run` (the default) or `skip`.

`/nightshift:nightshift` is the method itself: how to work an item, park a decision, keep a snag
log, and run product evolution. The agent loads it whenever a shift is running, so you rarely run it
yourself.

---

[Troubleshoot a stopped or refused shift](troubleshooting.md#troubleshooting) · [Documentation index](README.md#documentation)
