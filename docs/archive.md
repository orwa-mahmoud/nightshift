# Archive and continue

Archive files a finished shift so you can read it later. The run's folder is removed, and its
worktrees go once their branches are merged; anything left is named. What still needs you is
carried forward, where the next shift can reach it. Run
`/nightshift:archive` after you review a shift. It files the records; it does not complete
tasks.

## What happens to the records

Each shift gets one folder under `.nightshift/archive/`, laid out exactly like the live site, so a
filed shift reads the way it did while it ran:

```text
archive/2026-09-25/
├── punch-list.md            the whole list as the shift ended
├── receipts/                every receipt, the morning page, the timeline, and an index
├── inbox/
│   ├── decisions/
│   ├── parking-lot.md
│   └── snag-log.md
└── run/
    ├── shift-policy.json
    ├── shift-log.md
    └── usage/
```

The folder is named by `archive.layout`: by date (the default, `2026-09-25/`, then
`2026-09-25-shift-2/` for a later shift that day), by shift id (`shift-<id>/`), by name
(`archive-follow-ups/`), or by date and name (`2026-09-25-archive-follow-ups/`). The name is the one
on the punch list's title line — `# Punch List — Archive follow-ups` — and a shift with no name
files by date. Clock-out claims the folder, and filing the same shift again returns to it, on
whatever day you run Archive. You can also choose another archive directory within `.nightshift/`.

Only what is closed is filed, and each record lives in one place: filed once it is closed, live
while it is open. What still needs you is the exception: it is carried forward, not filed where
`ns decide` cannot reach it.

| Record | Filed | Stays in reach |
| --- | --- | --- |
| Punch list | The contract, the gates, and the ticked items. When the run has ended and nothing is open or stopped, the live list goes with the run folder | Open items that you carry forward become a plan under `staging/plans/`, with that run's contract and gates. Stopped items stay on the list and keep the folder. A decline leaves the open items on the run |
| Receipts | The receipts of ticked items, the morning page, the timeline, and an index of the folder | The receipts of open items |
| Snag log and decisions | Findings with a disposition, and decision files whose status is not open. When nothing is open or stopped, the rest are filed with the run. A notice is filed with the run either way | On a carry-forward: unanswered decisions move unchanged to `.nightshift/inbox/decisions/`, and open snags move to `.nightshift/inbox/snag-log.md`. A notice stays with the run. On a decline they stay with the run while an item is open or stopped |
| Shift log, usage readings, policy | Moved into `run/` | A fresh shift log |
| Work orders | Orders ticked in place | Pending orders |
| Product research and opportunity map | Research and terminal outcomes with their evidence | Candidate, building, and parked opportunities |

A finished run leaves nothing in `runs/` or in its worktrees. Once the shift has ended and the
list has no open item and no stopped item, what is left in `runs/<run>/` is filed at the same
paths under that shift's archive folder. Lease and lock files are dropped, not filed, and the
empty folder is removed. A page that holds only the shipped template, headings and a `Filed:`
pointer does not keep the folder. A paragraph you wrote does: Archive leaves that page and names
it. A file that could not be filed keeps the folder and is named. Filing one run does not move
another. A stopped item keeps the folder.

Once the shift has ended, Archive removes the shift's worktree if its branch is merged into your
checkout. A finished run also removes each helper's and reviewer's worktree the same way, then
removes the run folder. The branch is kept. A worktree whose branch is not merged, or that holds
changes that are not committed, stays and is named. A folder or branch that is already gone is
not an error.

When you are there and the ended run still has open items, unanswered decisions or open snags,
Archive asks once: "This run has N open items, N unanswered decisions and N open snags. Carry
them forward?" Saying yes sends the open items to a plan under `staging/plans/`, named from the
punch list's title, holding that run's contract, gates and open items. Those items leave the
run's list. Stopped items are not copied into the plan. A plan that already has that name is
kept, and the list is left as it is. Unanswered decision files move unchanged to
`.nightshift/inbox/decisions/`, where `ns decide` answers them, and `.nightshift/decisions.md` lists
them as live. A notice is not one of those: it is filed with the run. A decision file already there with different contents stays in the run and is named. Open
snag entries move to `.nightshift/inbox/snag-log.md`. Saying no leaves that as it was: open
items keep the run, and decisions and snags are filed only when nothing is open or stopped. An armed
run is never asked. Clock-out with automatic filing carries them forward on its own.

An item ticked, a finding handled, or a decision answered after the shift was filed joins that
shift's folder the next time Archive runs, and leaves the live files then. Each receipt keeps every
stretch of work across shifts, so a receipt filed later carries its full total; the shift's own
spend, open items included, is in its morning receipt.

Links between filed records keep working as written. A link to a record that stayed live is
adjusted in the filed page so it still reaches it; the filed page is the only copy. Archive also writes a history index with objectives, outcomes,
verification, evidence locations, and continuation context, so later shifts can revisit earlier
work without reconstructing every conversation. Missing information stays marked as missing.

## Finish an archive that was cut short

An archive notes its run and the folder it files into before its first record moves, and clears
the note when nothing it meant to file is left behind. If a crash, a full disk or a closed
terminal stops it part way, the note stays, Doctor reports it, and the app's Health page shows it
with its fix.

```bash
"<plugin folder>/runtime/ns" repair archive --shift <name> --check   # compare only
"<plugin folder>/runtime/ns" repair archive --shift <name>           # finish it
```

The repair compares the archive folder with what is still live, record by record. A record already
filed stays as filed, one still live is filed, and one that differs on the two sides is kept on
both and named for you to choose. The result is the archive an uninterrupted run leaves, and
running the repair again changes nothing.

It only finishes an archive you asked for. With nothing interrupted it says so and stops; it never
starts an archive, applies retention or deletes an original. It is refused while the run is armed,
while a process still holds its lease, and under a stop-work order.

## File automatically at clock-out

Set `archive.automatic=true` if you want filing included in the end-of-shift flow. It is off by
default. The gate ends the shift first, then asks the agent to run Archive before the session
finishes. That filing is unattended: open items, unanswered decisions and open snags are carried
forward without asking you. Automatic filing does not authorize deleting old history.

Prefer archiving between shifts. During an active shift with open items, Archive asks before
moving records so the current review remains intact.

## Start the next shift with the right contract

Review anything still open, and any opportunity still being built. Open items that were carried
forward are a plan under `staging/plans/`, with the contract and gates of the run they came from.
Unanswered decisions are in `.nightshift/inbox/decisions/`, and open snags are in
`.nightshift/inbox/snag-log.md`. While an item is still open or stopped on the run, that run's
contract and gates still bind it, and the run folder stays. When the run finished with nothing
open, its contract was filed with the items and the folder is gone; the next cut starts from a
list you compose, or from the plan Archive wrote. Use
[Start](commands.md#command-reference) to continue queued work or
[Hunt and Quality](shift-modes.md#shift-modes) to compose the next shift. Prior evidence can inform that work;
an archived action is not permission to repeat it.

## Keep or prune history

History is kept indefinitely by default. Retention settings can make old generated records
eligible for removal, but Archive previews the exact paths and requires an explicit confirmation
before deleting them. Live work and owner-authored files are outside that pruning operation.
See [retention and archive settings](knobs.md#shift-handoff-and-archive) and the
[Archive contract](../plugins/nightshift/skills/archive/SKILL.md) for the precise boundaries.

[Read the receipts and token usage](receipts.md#receipts-and-token-usage) ·
[Review the morning receipt](morning-receipt.md#the-morning-receipt) · [Documentation index](README.md#documentation)
