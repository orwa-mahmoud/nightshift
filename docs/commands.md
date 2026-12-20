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
| `/nightshift:start` | Works the queued items without questions; offers drafts only when the list is empty. |
| `/nightshift:hunt` | Composes tonight's shift: pick ready-made shifts, set the hours, add your scope. |
| `/nightshift:quality` | Surveys quality debt; you choose review first or run directly. |
| **While it runs** | |
| `/nightshift:status` | What got done, what got parked, and what got stuck. |
| `/nightshift:doctor` | Diagnoses the workspace: facts, warnings and next actions. Never repairs. Can export a local support bundle, never uploaded. |
| `/nightshift:stop` | Issues a stop-work order and stands down recovery. Open boxes and the deadline are kept. |
| **After the shift** | |
| `/nightshift:archive` | Files the shift into its own folder, `.nightshift/archive/<YYYY-MM-DD>/` by default, laid out like the live site. Open work keeps the contract live. A finished run's contract is filed with its items and the run folder moves. |
| `/nightshift:organize-history` | Organizes the filed records into a short summary in the history index and one detail file per subject under `.nightshift/archive/history/`, connecting every decision, rejected option and open question still in force to the record it came from. Keeps every original. Say it in your own words: which runs, which topics, how to group them, "older than two months". Running it again over an unchanged history changes nothing. |
| `/nightshift:history-cleanup` | Organizes the history exactly as `/nightshift:organize-history` does, then deletes the condensed originals you approve. Each deleted path is recorded with the date and where its facts now live, and every other mention of it, as a link or as plain text, is repointed. "Apply directly" deletes without asking first. |
| `/nightshift:clean` | Previews the leftovers of temporary files that finished, stopped or filed runs no longer need, and removes them when you say so. Never touches records, logs, evidence, usage, settings or worktrees; flags a worktree a done run left for you to review. |
| `/nightshift:reset` | Drops the runtime markers and the deadline; keeps the punch list and history. |
| `/nightshift:purge` | Deletes this project's `.nightshift/`. Does not uninstall the plugin. |

You can also write items in the punch list by hand, one checkbox per task;
[the example punch list](../examples/overnight-webapp.md) shows the anatomy with filled items. You
review the local commits or artifact receipts yourself: push only in repository mode, or forbid
pushing outright with `NIGHTSHIFT_FORBIDDEN_COMMANDS` set to `git .*push` ([tool rules](knobs.md#tool-rules)).

## Start

With work in the punch list, `/nightshift:start` asks nothing and works it. With an empty list, it
offers your staged drafts for approval. Before it arms, it runs a preflight that prints one `ok`,
`warn` or `refuse` line per check, and it refuses to arm when something would stall the shift.

[Setup](setup.md#setup) explains Setup's questions, [Shift modes](shift-modes.md#shift-modes) gives
copyable Hunt and Quality requests, and [The plan room](plan-room.md#the-plan-room) covers planning.

## Terminal controls

These run from any terminal, with no model and no tokens, in the folder that holds `.nightshift/`
(or pass `--project <path>`). Below, `ns` is `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns"`; on native
Windows, `ns.ps1` takes the same verbs.

In a terminal outside the agent, set `NIGHTSHIFT_HOST` to the host that installed the plugin
(`claude`, `codex`, or `cursor`). For example, prefix a Codex command on macOS or Linux with
`NIGHTSHIFT_HOST=codex`, or set `$env:NIGHTSHIFT_HOST = 'codex'` in PowerShell.

| Command | What it does |
| --- | --- |
| `ns stop-shift [--shift <name>]` | Records a stop-work order and stands down recovery for the selected run. The active session honors the order at its next stop attempt. Open items and the deadline are kept. |
| `ns reset-shift [--shift <name>]` | Drops the runtime markers, the deadline and a leftover STOP. Keeps the punch list, the history, and what open items have already spent. |
| `ns purge-workspace --confirm-path <path to .nightshift>` | Resets, then deletes this project's `.nightshift/`. Does not uninstall the plugin. |
| `ns plan-new --name <name>` | Starts a plan file from the shipped contract with no checks. Keeps a plan that already has the name. |
| `ns plan-item <id> --from <plan> --to <plan> [--copy]` | Moves one item from one plan into another. The id is the `<!-- id: ... -->` comment on the item's line, and the block is that line and the lines under it, up to the next top-level box or heading. It lands at the end of the target plan's `## Items`. A target plan that does not exist is created the same way `plan-new` starts one. `--copy` leaves the source and gives the new block a fresh id. A ticked item stays until it is unticked. A name that is a live run's punch list stays until that run is stopped. Prints `moved <id> <path>` or `copied <id> <new-id> <path>`. |
| `ns plan-exit` | Leaves the plan room. |
| `ns plan-record --plan <name> [--action proposed\|approved\|reviewed] [--by <name>]` | Prints who proposed, approved, started and reviewed a plan, and at which revision; with `--action`, adds one line under your name at the plan's current revision. The record gates nothing. |
| `ns decide <id> approve\|reject\|answer\|follow-up\|later\|ignore [--by <name>] [--note <text>] [--plan <name>] [--submission <id>]` | Records an answer on one parked decision and rebuilds the pages that list it. `answer` gives an answer in words. `follow-up` adds one open item to the named plan, creating the plan when it is missing, and links the item and the decision to each other. With `--submission`, the first answer is the answer and the same submission sent again changes nothing. `later` puts the question into a draft and leaves the default in force. |
| `ns decide <id> label [--priority <name>] [--tags <name>,<name>]` | Sets a decision's priority or its tags, answered or not. An empty value takes them off. |
| `ns draft list\|show\|new\|set\|plan\|drop\|reopen` | Known work for a later shift, one file per draft or idea. `new` and `set` take a title, a body, a priority, tags and the drafts it waits for. `plan <id>,<id> --plan <name>` puts drafts into a plan, started when it is missing, and links both ways. `drop` keeps the file with its reason, and `reopen` puts it back. |
| `ns snag list\|close\|draft` | The findings still open in the snag logs of every live run and of the project. `close <id> --as <disposition> --note <text>` writes the disposition at the end of its bullet. `draft <id>` keeps it for later as a draft and links the two. |
| `ns decide <id> wait [--seconds <n>]` | Returns once the decision is answered, printing the answer, or after the seconds named. |
| `ns review comment\|reply\|accept\|send-back\|show --shift <name> --item <id> …` | Works an item's review record beside its receipt: a comment (`--kind note\|question\|request --on <section> --text <text>`), the agent's reply (`--comment <id> --text <text> [--commit <sha>]`), an acceptance, or sending the item back (`--reason <text> [--to next\|plan\|now] [--plan <name>] [--place <n>]`), which opens a linked revision carrying the reason as an added done criterion. The receipt itself is never changed. |
| `ns review finding\|finish\|set-aside --item <id> …` | A Reviewer's part of the shift: it records a problem (`--what <text> [--serious]`) and gives its verdict with `finish`. The Coordinator lets a finding stand with `set-aside --finding <n> --why <reason>`. |
| `ns integrate --item <id> [--repository <name>] [--without-review <reason>] [--commits-of <id>]` | Merges a Builder's finished work into the shift. Where the plan asks for a review, a verdict must stand on the work as it is and no finding may be open, also for work merged by hand and for what the Coordinator built. `--commits-of` names the other item that later commits to the reviewed files belong to. A refusal names what is missing and the command that moves it on. |
| `ns catalog folder\|move\|copy\|new\|save\|hide\|show\|delete\|use --key <key> [--catalog <name>] [--for team\|me] …` | Shapes a catalog's own folders: the team's in the project (`--for team`, the default) or yours for every project (`--for me`). Makes and moves folders, moves an entry, copies the entry in force to change it, starts one from the template, saves a text after checking it, hides an entry or shows it again, deletes your own, and puts a shift entry's ready item into a plan. The shipped catalog is never written. |
| `ns recall [--shift <name>] --find "<words>" [--max <n>] [--around <chars>]` | Prints up to n short excerpts of the run's own earlier session around the words, where this computer still keeps that session, and writes nothing. A run with none prints `unavailable`; a shift never needs it to carry on. |
| `ns ask-owner [--shift <name>] [--mode default\|ask] [--wait <minutes>] [--on-timeout default\|defer\|wait] [--unset <key>]` | Prints how the owner is asked about a parked decision and where each value comes from, after any change named. A change goes to the shared rules file, or with `--shift` to that run's own. |
| `ns agents [--role coordinator\|builder\|reviewer] [--host <host>] [--model <name>] [--effort <level>]` | Prints the Coordinator, Builder and Reviewer defaults, and with `--role` sets the host, model or effort you name. A flag you leave out keeps its value, including that role's fallback and wait. An empty value clears the field. A host is one this plugin knows, and an effort needs a model. Refused while a shift is armed. |
| `ns agents (--plan <name>\|--shift <name>) --item <id> [--builder <spec>] [--review <spec>] [--fallback <spec>]` | Prints one item's Builder, Review and Fallback lines, and with a spec writes that line. A spec is `none` for Review, or `<host>`, `<host> model <name>`, or `<host> model <name> effort <level>`. Fallback entries are separated by `;`. An empty spec removes the line. These are the lines a shift reads. |
| `ns start-shift --plan <name> --host <host> [--background] [--settings <name>] [--branch <name>] [--model <name>] [--effort <level>]` | Starts a waiting plan as a run of its own, in its own folder and git worktree. With `--background`, a headless worker and the run's watchman work it while your conversation stays free. `--model` and `--effort` are that headless worker's model and effort. Without `--background`, Start continues in the conversation already open, on the model that conversation already has. With `--settings <name>`, the run reads your settings file of that name in `.nightshift/settings/` over the team's rules, for that run alone. `--branch` names the branch the run works on: your current one, an existing work branch, or a new one from the remote's default branch. Running it again finishes a run that stopped part way and never starts a second worker. |
| `ns hosts [--json] [<host>]` | Prints every supported host, in name order, or only the one named: whether its CLI is installed, its version, whether it is signed in where the CLI can say so, its provider connections, what it has of Nightshift, what it offers, and the model ids of its default connection. `--json` prints every connection with its models. Custom workers follow the hosts. Writes nothing and reads no key. A probe that has not finished in ten seconds is ended. |
| `ns projects` | Lists the person's Nightshift projects, one absolute path per line, from the per-user folder (`$XDG_CONFIG_HOME/nightshift/projects.md`, or `$HOME/.config/nightshift/projects.md`; `$env:APPDATA\nightshift\projects.md` on Windows). |
| `ns projects add [folder]` | Adds a folder. With no folder, adds the project this command runs in. Setup and a shift already add their project once; a second add changes nothing. |
| `ns projects remove <folder>` | Removes one path. A path whose folder is gone stays listed as missing until this removes it. |
| `ns projects found` | Lists the Nightshift projects Claude Code, Codex and Cursor have worked in that the list does not hold yet, one path per line. It reads those agents' own records of the folders they ran in, never the whole disk, and leaves out a folder only Nightshift's own workers ran in. |
| `ns projects import` | Adds every project `ns projects found` lists, printing `added` and the path for each. |
| `ns character [--shift <name>]` | Prints who the agent that asks acts as in its shift: its role, its character's text and its skills by key. `skill <source>/<key> [<file>]` prints a skill's instructions, or one of its files, when that skill is on for the agent's own assignment. `list [--plan <name>]` prints every agent the punch list names with its model, character and skills, and what stands in its way. See [Characters and skills](characters.md#in-a-shift). |
| `ns start-agent --item <id> [--host <host>] [--shift <name>] [--review] [--model <name>] [--effort <level>]` | Hands one open item of a running shift to a headless helper on that host. `--review` starts a Reviewer instead: it reads the work where it is, records what it finds and its verdict, and does not edit. What the command omits, the host included, comes from the item's line, then its character's preferred model, then `agents.builder`, or `agents.reviewer` when `--review` is set, whose model is used only on that entry's own host. Starting it again for an item whose helper has ended resumes that helper in its own worktree and keeps its commits and uncommitted files. A helper that is still running is refused. |
| `ns competition start\|show\|account\|judge --item <id> [--shift <name>] …` | Several candidates for one item. `start` starts a Builder for each candidate the item's `Candidates:` line names, in its own worktree, at the item's pace; `--judges` starts the Judges the item names, once every Builder has ended. When one cannot start, `--without <n,n> --why <text>` goes on without that candidate and keeps the reason in the record. `show` lists each candidate, each Judge and every verdict. `account --candidate <n>` prints the file a candidate's Builder writes its own account to. `judge --candidate <n> [--with <n,n>] --why <text>` records the verdict and writes the receipt's `## Competition` section; `--recommend` records one that waits for whoever decides. It merges nothing. |
| `ns start-agent --item <id> --custom <name> [--shift <name>] [--review]` | Hands the item to the custom worker named under `agents.custom`. The command in that entry is the whole launch. |
| `ns start-preflight` | Prints the checks Start runs before it arms. |
| `ns sample-projects --add DIR` | Fills an empty folder with six invented projects for trying the app: one with ten decisions waiting, one with a plan ready to start, and one that needs a repair. It never writes over anything. |
| `ns shift-estimate --items 5` | Estimates time and tokens per item from your past receipts, with a suggested deadline and budget. Needs at least three readings. |
| `ns link-workspace --host-root <path> --workspace <path>` | Points a task folder at the workspace that already holds `.nightshift/`. |
| `ns work-mode` | Prints the work mode Setup offers for the project: `repository` when it is a Git repository or one immediate non-hidden child is, otherwise `artifact`. Exits 2 on a disposable scratch path. Writes nothing. |
| `ns work-target --path <folder> [--mode repository\|artifact]` | Records the folder shifts work in and its mode (default `repository`), then prints `work-target <path> mode <mode>`. In repository mode the record is the top of the Git repository that holds the folder. Exits 2 on a disposable scratch path. |
| `ns export-support` | Writes a local support bundle, with known sensitive fields left out. Never uploaded. |
| `ns archive-receipts [--shift <name>]` | Files one finished shift into its archive folder. With several runs, files the run you name and no other. A run with nothing open or stopped leaves nothing in `runs/`. |
| `ns repair archive [--shift <name>] [--check]` | Finishes an archive that was started and cut short. It compares the archive folder with what is still live, files only what was left, and keeps both sides of a record that differs. `--check` prints the comparison alone. It starts no archive, applies no retention, and is refused while the run is armed, a process holds its lease, or a stop-work order stands. |
| `ns repair record --file <path>` | For a record that cannot be read, or is gone. Keeps the bytes that are there beside the file, then puts the record back from the last commit that touched it or the version Git has staged, when those leave no doubt. Copies that disagree are written beside the file as candidates and nothing is put back. Exits 3 when the choice is yours. |
| `ns repair hooks --host <host>` | Installs the plugin into that host, or updates the copy it has, with the host's own commands, so its hooks load. |
| `ns doctor [--json]` | Prints the diagnosis `/nightshift:doctor` shows, and writes nothing. `--json` prints it as findings: each is `works`, `attention` or `broken`, names its area, says what to do, and carries the `ns` command that makes the fix where one does. |
| `ns setup-project --project <folder> [--mode repository\|artifact] [--verificationProfile fast\|balanced\|strict\|custom] [--hours <n>\|null] [--execution review-first\|run-direct] [--toolingPolicy existing-tools\|review-missing\|auto-add] [--worktree yes\|no]` | Sets a project up in one step with the shipped value for every choice not named: the state folder, the rules file from its template, the work target and mode, and the composition defaults. It never writes over a file that is there, and it leaves the checks for Setup or for you. A choice that is not one is refused before anything is written. |
| `ns experience [app\|plugin\|later]` | Prints how you chose to use Nightshift, or records it: the app beside the plugin, the plugin only, or decide later. Setup asks once while nothing is recorded. It installs nothing. |
| `ns time-states [--shift <name>]` | Shows where a run's time went: every stretch of every item's workers as working, usage limit, owner stop, interrupted, blocked or no activity recorded, with the wall-clock and worker totals of each. Reads the run's event logs and, for earlier runs, their pauses, resumes and watchman lines. Writes nothing. |
| `ns verify [--alerts] [--json]` | Checks every attributed action in the workspace's and each run's event streams, and each plan record line, against the key roster and your own trust store: unsigned, unknown, invalid, revoked, verified, disputed or stale, with the reason, the introducing commit and pull request when Git knows them, conflicting approvals, and the agent's authority weighed apart from the signature. `--alerts` lists only claims in your name that do not verify as yours. Exits 3 while an action the rules' `signing.require` names does not verify. Writes nothing and never claims the clone holds every revocation. |
| `ns sign --action <key> --target <id> --outcome <text> [--role <role>] [--shift <name>]` | Records an action bound to the current revision of the record it names (`plan:`, `item:`, `file:` or `action:`), as one line of the writer's own event stream. Your device key signs only after you type yes in a terminal; `--agent-session` signs with that session's granted key, within its grant; `--unsigned` records it unsigned, refused for an action `signing.require` names. A retry with the same `--action-id` records nothing twice. |
| `ns dispute <actionId> --reason <text>` | Records a dispute of an action as a new action signed with your key, after you confirm in a terminal; the original stays. |
| `ns keys [register\|endorse\|revoke\|rotate\|trust\|grant ...] [--json]` | Lists the roster's keys with your trust in each, or changes them after you confirm in a terminal: register a device key, vouch for another of your keys, revoke a lost one from another device, rotate, record a fingerprint you compared out of band, or grant an agent session a key scoped to named actions until a set time. Private keys stay in the keychain or a file only you can read in your user folder. |
| `ns files [--json]` | Lists every file and folder the workspace's layout names with its lifecycle (temporary, operational, historical, derived or personal), its writer, its path, whether it is present, what proves it kept and when Cleaner may take a leftover of it. Writes nothing. |
| `ns clean [--shift <name>] [--apply] [--json]` | Lists the leftovers of temporary files whose release now holds, each with its size and reason, what it skips and why, and worktrees a done run left; writes nothing. `--apply` checks each again under the site lock, removes it only when it is the same file and still takeable, and records the pass in each covered run's shift log. The rules file's `cleanup` block sets exclusions, releases taken, days kept, and an automatic sweep after completion or archive. |
| `ns retain-history [--json] [--apply --approve <fingerprint>:<path> ...] [--export <dir>] [--restore <archive>]` | Previews history retention, writing nothing: storage by category, each candidate the rules file's `retention` block expires with its rule, reason, size, linking records, Git tracking and recoverability, and each protected item with why. `--apply` removes only the approved candidates, each checked again under the site lock, while no run is armed, and records every removal and skip in the archive's retention log. `--export` writes a verified `.tar.gz` with a SHA-256 manifest first; `--restore` puts one back. Never runs `git rm` or rewrites history. |
| `ns share [--set <category\|path>=shared\|personal ...] [--apply] [--accept <path> ...] [--json]` | Shows what the project shares through Git: each category (plans, decisions, receipts, evidence, events, catalogs, rules) and path, its actual files, whether Git tracks, ignores or does not know it, links others cannot follow, and secrets, keys, sessions, runtime state or databases that would be shared. `--set` previews a change; `--apply` rewrites only Nightshift's own block of `.nightshift/.gitignore`, keeps the owner's lines, and lists tracked files the index now holds unexpectedly. Never stages, untracks, commits, pushes or changes a remote. `--accept` lets pulled rules, plans or catalogs bind. |
| `ns room [--init-git] [--promote <path> [--apply]] [--json]` | Names the person's room outside the repository. `--init-git` gives it its own local Git history; `--promote` previews copying a personal record into the shared tree with what it links to and anything sensitive, and copies it on `--apply` without staging. |
| `ns plan-write --plan <name> --revision <rev> --from <file>` | Replaces a waiting plan's text with the file's, only while the plan is still at that revision, under the site lock; otherwise prints the plan's current revision and writes nothing. |
| `ns pages` | Rebuilds the pages that are views of the records. The history index gets a table of one row per filed shift, newest first, and each filed shift's receipts index links to that page. A missing field reads unavailable. The history entries stay as written. Each run's parking lot becomes a table of its decision files: a bullet below the `---` line becomes a decision file, and any other text there stays. Notices, a watchman revival or a stop at a usage limit, are listed under Information on that page. `.nightshift/decisions.md` lists every decision of the project. |
| `ns send-message --shift <name> --text "<text>"` | Sends a running shift a question or an answer. Its worker sees it at its next tool call and replies in the run's messages file, which the command prints. Without `--text`, reads the message from stdin. |

Use `stop-shift --shift <name>` to target a named run. With several runs and no selection, the
command lists the run names without stopping any. A manual stop-work marker takes effect at the
agent's next stop attempt. Layout 3 uses `.nightshift/runs/<run>/STOP`, and older layouts use
`.nightshift/STOP`. Write it in the workspace that owns the run state. When the
deadline of a stopped shift has passed, Start says so and goes on without one;
`ns start-shift --shift <name> --hours <n>`, or `--until <time>`, gives the shift a new one.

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
ones you added by hand after them, and `model <id> default` marks the CLI's own default. Claude
Code's CLI has no command that lists models, so its models are read from the CLI's answer to an
initialize request, aliases first, without sending a prompt. A host with no models, listed or
added, is a single `model default` line, and a launch then passes no model flag. A host that is not
installed leaves `version`, `signed-in` and `model` empty. Custom workers come after the hosts:

```text
custom local
command my-agent
installed yes
```

`command` is the template's first word. `installed` is whether that program is on `PATH`. The
model ids and the custom names are yours; `local` and `my-agent` above are the shape, not a
shipped worker. [Owner knobs](knobs.md#workers) is the `agents` block those commands read.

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
punch list, that permissions won't stall a headless run, that nothing is registered twice — then
prints the launchd plist (macOS), crontab or systemd entry (Linux), or Task Scheduler XML (native
Windows) for this project and the one command that installs it. **It registers nothing itself.**

Two things it will tell you, worth knowing in advance: **the items must be in the punch list before
the scheduled time**, because a start works the list it finds and promotes nothing; and **a sleeping
machine runs nothing** — launchd defers a missed job to the next wake, cron loses it, and only
`pmset repeat wakeorpoweron` makes a Mac wake for it.

### When you have no credit left

The moment you most want to schedule a run is often the moment your quota is gone — and then no
slash command works, because a command is read by the model. The generator underneath is plain
shell that spends no tokens and needs no session:

| Command (`ns` is `"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns"`) | What it does |
| --- | --- |
| `ns schedule --preflight` | Checks both hosts. Writes nothing. |
| `ns schedule --at 04:05` | Prints the config and the command that installs it. |
| `ns schedule --at 04:05` with Codex as the schedule default | The same entry, run by Codex inside the project: it edits, tests and commits there and never asks for an approval. |
| `ns schedule --at 04:05 --access full` | A Codex entry without the sandbox. `schedule.codexAccess` in `rules.json` sets the default. |
| `ns schedule --at 04:05 --target systemd` | Prints a user `.service` and `.timer`. Never runs `systemctl`. |
| `ns schedule --list` | Shows what is already registered for this project. |
| `ns schedule --remove` | Prints the command that unregisters it. |

Run it from a terminal with `NIGHTSHIFT_PLUGIN_ROOT` set to the absolute installed plugin directory.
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
is one file in the per-user Nightshift folder, under `schedules/`. Each start is a file under
`schedules/starts/<schedule-id>/`, with when it started and ended, how it ended, and the time and
tokens it used. A plan's start names the shift it began, a prompt's the conversation. A missed time
is a start whose outcome is `missed`.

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
ns schedule show --start START-ID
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
