# Archive and continue

Archive files a finished shift so you can read it later, and carries what it left open to the project, where
the next shift can reach it. Run `/nightshift:archive` after you review a shift, or in a [terminal](commands.md#terminal-controls):

```bash
ns archive-receipts --shift <name>
```

Filing ticks nothing and completes no task.

## A finished shift is filed whole

A shift is finished when every item is done and the session clocked out. Its whole folder moves from
`shifts/` into the archive, hidden files and your own notes included, so it reads the way it did while it ran:

```text
archive/night-work/
├── README.md                the home page: the contract, every item with its state and its receipt, and the pauses
├── contract.md              the contract as the shift ended
├── gates.md                 the gates as the shift ended
├── items/                   one file for each item, with its box
├── plan-record.md           who proposed, approved and started it
├── receipts/                every receipt, the morning page, the timeline, and an index
├── inbox/
│   ├── decisions/
│   ├── parking-lot.md
│   ├── snags/
│   └── snag-log.md
├── agents/                  the record of each Builder, Reviewer and Judge
└── runtime/
    ├── shift-policy.json
    ├── shift-log.md
    └── usage/
```

The folder has the name on the contract's title line: `# Punch List — Night work` files under `night-work/`,
and a second shift of that name under `night-work-shift-2/`. A shift with no name files by date.
`archive.layout` files by date, by date and name, or by shift id instead, and `archive.root` chooses another
folder inside `.nightshift/`. Filing the same shift again returns to its folder, on whatever day.

Until you archive it, a finished shift keeps everything in its folder under `shifts/`, the settings it ran with
and its findings included, and the archive holds nothing of it.

The folder's name can hold the day the shift stopped. The day it was archived is recorded in the folder's
`.shift-id`, and the app's Archive and the shift's page show that one. For a shift archived before the day was
recorded, the Archive says that it is not recorded.

Links keep working as written, and the filed page is the only copy. Only the runtime's own markers are
removed. Archive also writes an entry in the history index, with the objective, the outcome, the
verification and where the evidence is.

## What is carried to the project

What a filed shift leaves open goes to the project first, each record once:

| Left open | Goes to | Answer it with |
| --- | --- | --- |
| A decision you have not answered | `.nightshift/inbox/decisions/` | `ns decide`, the plan room or the app |
| A finding with no disposition | `.nightshift/inbox/snags/` | `ns snag` |
| An unfinished item, when you file a paused shift for good and do not close it | a draft of its own in `.nightshift/staging/drafts/` | `ns draft plan <id> --plan "<name>"` |

Each copy names the shift and the item it came from, and a reference with how it stood stays in the filed
shift. A draft keeps every line of its item, what it waited for, and links to its receipt and evidence.
Answered decisions, handled findings and notices are filed with the shift.

The archived shift's home page and the app say where each went. An item that became a draft reads
**moved to drafts** on the home page and **Moved to Drafts** in the app, and the app links to the draft.
One that was closed reads **already done** or **not needed** on the home page, and **Already done** or
**Not needed** in the app. The count at the top of the app names each kind apart from the done ones. A
decision reads **Moved to the project's Decisions** and links to it there, where you answer it; once you
have, the shift's page shows the answer.

A draft that came from an archived shift can turn out to be done already, or not needed. Choose **Already
done** or **Not needed** in the draft's menu in the app, or run `ns draft already-done <id>` or
`ns draft not-needed <id>`. The draft moves from the project into the shift's own `drafts/` folder, the
shift's item says how it was closed, and the home page shows that. **Drop** instead keeps a draft in the project, where you can put it back.

## A paused shift stays

A shift with an item still open, or stopped at its budget, is paused, and Archive leaves it exactly as it is:
its whole folder stays, finished items included, and Start [resumes it](shift-lifecycle.md#pause-and-resume).
An open item of a paused shift, or of a shift that never armed, can be marked already done without archiving: `ns tick --already-done <item>`
writes that the owner marked it and when, and `ns tick --take-back <item>` takes that mark back until the
shift is archived. When that was the last open item, the shift is finished and Archive asks nothing about it.
The mark or take-back is refused when the home page or the shift log cannot be written.

When you are done with it although its work is not, file it for good:

```bash
ns archive-receipts --shift <name> --carry-forward
```

Unfinished items stay unfinished in the archive and become drafts in the project. Close one that needs no
draft with `--close <item>=already-done` or `--close <item>=not-needed`, once for each item: its box stays as
it was, and a line under it in the filed list says how it was closed and when.

The app and Archive ask first. The app names each unfinished item, to move to Drafts or close as **Already
done** or **Not needed**, and each open decision, to keep open in the project or answer right there. Nothing
moves until each has a choice. While an agent, a subagent or the watchman works on the shift, nothing is filed.

A paused shift, a finished shift, or a shift that never armed, that the owner does not want to keep can be deleted: `ns delete-shift --shift <name> --check`
lists each worktree, its uncommitted files, each branch with whether it is merged and into which one or how
many commits would be lost, and what stays. A branch is merged when its tip is in another local or
remote-tracking branch. `ns delete-shift --shift <name> --name <name>` deletes it after
the name is typed. Only a worktree, uncommitted work or branch named on the command goes. Uncommitted work named alone puts each listed tracked file back to HEAD, removes each listed untracked file, and leaves the worktree and its branch. `--shown-uncommitted` with `--shown-file` refuses the delete when those files are not the ones there now. It is refused while
anyone works on the shift, when Git cannot say what deleting a branch would lose, and it never takes the
owner's own checkout or its current branch.

## File a shift that still works

`ns archive-receipts --shift <name>` on an armed shift copies the receipts of its finished items, so you can
read them in the archive, and says that the shift stays live. The shift works on. Run it as often as you
like: each later filing, the final one included, replaces the earlier copies. A copy you changed in the
archive yourself is never replaced; the filing names it and keeps both.

## Worktrees

Builders' worktrees [leave during the shift](agents.md#worktrees-leave-by-themselves). Archive tries the rest
again and removes the shift's own worktree once a branch holds its commits, no file is only there and no
program runs from it. Branches always stay.
What their agents wanted to keep is in the shift's `keep/` folder, which is filed with the shift.
A worktree that stays is named with the reason. Archive does not come back to it: remove it with Git once you
have what it holds.

## Finish a filing that was cut short

A filing that leaves anything where it was says what and why, and exits with status 4. Nothing is lost: each
record is in the archive, still live, or both. A crash, a full disk or a closed terminal can do the same, and
then Doctor and the app's Health page report it.

```bash
ns repair archive --shift <name> --check   # look only
ns repair archive --shift <name>           # finish it
```

| Exit | Meaning | What to do |
| --- | --- | --- |
| 0 | Nothing is left to file | |
| 4 | Something is still live, and is named | Put right what it names, such as a denied write or an agent at work, then run it again |
| 3 | What is left is your choice | Each choice is listed with the command that makes it |
| 2 | Refused, nothing changed | The shift is armed, or a process still works on it |

Running it again is safe: what was already carried or filed is not carried or filed twice. A record that differs
on the two sides is kept on both and named. It finishes only a filing you asked for, never starts one, and
deletes no original. It also lists the folders a filed shift left behind, and
[older planning records](migrate.md#older-planning-records).

## File automatically at clock-out

Set `archive.automatic` to `true` to file a finished shift when it ends. It is off by default. The gate ends the
shift first, then asks the agent to run Archive before the session finishes. A paused shift is never filed this
way. Automatic filing does not delete old history.

## Start the next shift

A new plan starts from the contract its profile picks, so nothing of the last shift's contract binds it. Open decisions
wait in the project's inbox, unfinished work in the drafts, and the plan room walks you through both. Use
[Start](commands.md#command-reference) for a waiting plan, or [Hunt and Quality](shift-modes.md#shift-modes)
to compose the next shift. Earlier evidence can inform that work; a filed action is not permission to repeat it.

## Keep or prune history

History is kept indefinitely by default. Retention settings can make old generated records
eligible for removal, but Archive previews the exact paths and requires an explicit confirmation
before deleting them. Live work and owner-authored files are outside that pruning operation.

When you have old shifts [condensed](commands.md#command-reference) into a short history, a set of rules
decides what it keeps, such as every rejected option with its measured result. Settings in the app shows
the rules in full under the project's archive settings, where you can edit them or go back to the built-in
ones; `ns history-rules` does the same. They never approve a deletion, and they cannot drop the line that
records one. When a later version changes the built-in rules, your copy stays as it is, and Settings,
Health and Doctor show how the two differ.

To add a rule without copying the rest, write it in the box for your extra rules, or tell your agent:
"from now on, also keep every price we agreed". Extra rules are followed on top of the rules in use, and win
where the two disagree, while the built-in rules keep changing with each version. They are kept in
`.nightshift/settings/extra-history-rules.md`, which a team shares with its other settings.

Every clean-up that condenses records names the rules it used in its report: the built-in ones or your copy, and
your extra rules.

See [retention and archive settings](knobs.md#shift-handoff-and-archive) and the
[Archive contract](../plugins/nightshift/skills/archive/SKILL.md) for the precise boundaries.

[Read the receipts and token usage](receipts.md#receipts-and-token-usage) ·
[Review the morning receipt](morning-receipt.md#the-morning-receipt) · [Documentation index](README.md#documentation)
