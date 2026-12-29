# Receipts and token usage

Receipts answer three questions: what did the agent deliver, how was it checked, and what did each
item consume? They live under `.nightshift/shifts/<shift>/receipts/`: a runtime-written index, one model-written
file per punch-list item, and the morning receipt. You can read an unfinished item's progress
without waiting for the whole shift to end.

## Read the work item by item

The index, `receipts/README.md`, opens with the timeline, then the item table, then one line on
how long the work took. The chart is `timeline.svg`, beside the index, and the page links it as
an image. It is drawn from the same sessions each item receipt lists: one bar per session, not
one bar from the item's first start to its last end. When no session has a span, there is no
chart.

Each item is a row. Each session is a bar in that model's colour. Sessions that follow each other
sit on one line and meet: a bar runs on to the next session's start. Sessions at the same time
stack on the next line. A thin grey border wraps the item, on the edge of the fill. The bars do not name
the model. Point at a bar to see the item, the model, the clock times, and the tokens. A
coordinator's closing tick, recorded after a Builder worked the item, is not drawn as its own bar.
The caption under the title says the same rule the chart follows: work done one after another
sits on one line; work done at the same time stacks. The axis is local time.

The legend sits in the top-right corner. It lists every model that worked, a swatch of its
colour, and that model's total working time and tokens. Working time reads as hours and minutes
(`1h 25m`). Input and output are shown when the host reported them (`19.7k in`, `90 out`). Input
includes cached context that was re-read on every turn. The line under the table says so:
"On the chart, in includes cached context re-read on every turn." The model that read the most is listed
first; a tie goes by name. Colours are fixed by model family:
Opus, Sonnet, Haiku, Grok, Gemini, GPT and Composer, and a grey for any other name. The longest
family name found in the model id wins, so two Claude models of the same family share a colour
and a Claude id is shown under a short name (`Opus 4.8`). Any other id is shown as recorded.

Under the table: how long the items took, how long they would have taken one after another, and,
when more than one ran at once, the most that did.

Each item has its own file: what was delivered, why, what was tried and rejected, verification,
outputs, and related snags or decisions. While it runs, a short progress paragraph records what is
done and what remains. The closing paragraph replaces that when the item finishes.

## Database changes

An item that changes a database writes `database.md` in its receipt folder: one table of the
tables and columns it added, removed, changed or renamed, with types, details and references.
Nightshift draws the item's `database.svg` from it, and the receipt's Database changes section,
after Verification, shows that diagram. The agent looks at it, and where it does not explain the change
well, draws its own `database-picture.svg`, shown first with the drawn diagram one link away; Nightshift
never writes over that file. Set `receipts.evidence.ownPictures` to `off` to always show the drawn one. A new table is green and marked ＋, a removed one red and
dashed and marked －, a changed one amber and marked ～, and an existing table it relates to is grey
and dashed, with only its keys. Primary keys, unique columns and
columns that point at another table are marked `PK`, `UQ` and `FK`. Columns carry the same marks; a rename shows the old name removed
and the new name added, and a changed column shows the old value beside the new one. Indexes, enum
values, views and functions are listed under the diagram, and a dropped table or column, a narrowed
type, or a not-null column added without a default gets a ⚠ line. A data-only migration gets one
line and no diagram.

`receipts/database.svg` is the whole shift's net change, drawn from every item's `database.md` each
time the index is written. The index shows it under the item table and links every receipt with the
section, marking one whose `database.md` is missing; the clock-out evidence check counts that file
as missing too. `ns pages` draws them all again, filed
shifts included. A shift that changes no database has no section anywhere. An owner's receipt
template decides its own sections.

A decision is its own file, under the shift's `inbox/decisions/`. Its header says whether the person
decided or the agent did, and names the agent by its program and model. `ns pages` rebuilds that shift's
parking lot from those files, and `.nightshift/decisions.md` lists every decision of the project.
The decision table's item link points at the item's receipt.

A snag is its own file, under the shift's `inbox/snags/`. `ns pages` rebuilds that shift's snag log
from those files.

At clock-out, the [morning receipt](morning-receipt.md#the-morning-receipt) is the compact ending
and evidence summary, linked from the top of the index. The
[example receipts](../examples/receipts.md#receipts) show an index and one item file.

## Done criteria, answered one by one

An item can say what done means as numbered criteria:

```markdown
# 4. Keep the export's heading.

- [ ] Done <!-- id: k7q2 -->

- Done when:
  1. The export keeps its heading.
  2. A reader finds the column by name.
  3. The old file still opens.
```

The shift is told how many criteria the item lists when it starts the item, and its receipt opens
with a `## Done criteria` section that answers each by its number: `met`, `not met` or
`not checked`, followed by the check or evidence that shows it. In the app, the open receipt
shows these first, as a checklist under "What was promised", so a review starts from the promise.
An answer of met with nothing to show for it counts as not checked, and so does a criterion the
receipt leaves out. Nothing here blocks a tick: the list is for you to read. An item written as
prose works as before and gets no such section.

## Comments, accepting and sending back

In the app, a finished item's receipt can be reviewed where it is read. Each section has a
Comment button; select a line first and the comment is about that line. A comment is a note (kept,
answered by nobody), a question (the agent answers it) or a request (work on that item). Which one
a new comment starts as is a setting. A question or a request reaches the shift that is running,
or the next one, once; the agent's reply shows under the comment with the commit that resolved it.

Accept marks the item reviewed. Send back needs a reason and never changes the finished receipt
or its criteria: it opens a revision, a new open item that links to the finished one and carries
its done criteria with your reason added as one more. You choose where the revision goes: the
project's drafts, for a later shift, a place in a plan, or the shift that is running. The item
keeps every time it was sent back, in order, and the shift's page counts comments still open and
items reviewed, sent back and waiting.

All of it is kept in the item's review record, `review.md` in the receipt's own folder, written
by `ns review` and shared through Git like the receipt. A filed shift's records are closed.

## What ran is recorded by the runtime

With `receipts.evidence.commands` set to `on`, each item gets a page of the commands the agent's host
reported for it: `commands.md`, in the item's evidence folder, with one link to it at the foot of the
receipt. Nightshift writes the page and redraws it when a stretch of work closes; the agent does not.
The setting is `off` by default, and then a receipt has neither the page nor the link.

Each command appears once, with where it ran, how it stands, how many times it ran and one line of
what it last said. A command that ran more than once also lists each attempt in order, and when two
attempts both end in a whole test report, the tests that started failing, stopped failing and kept
failing between them. A narrower rerun is a command of its own and never clears the suite it came
from. Commands that only read, such as `cat` or `git log`, are counted and not listed, unless one is a
check of the plan or the receipt names it.

| It shows | It never shows |
| --- | --- |
| The command with the value of every assignment, secret-named flag, sign-in header and URL sign-in left out | The command's output |
| Only the program's name for a program that handles credentials | A key, token or password |
| `passed`, `failed`, `stopped` or `unknown`, and the exit code when the host gave one | A pass the host did not report |

A result the host did not report is `unknown`. A command that ended well does not prove every test
passed. When a line of the receipt names a command in backticks and says outright that it passed or
failed, and its last observed attempt ended the other way, the page says so; a missing result, a
stopped command or a command the receipt does not spell exactly is never called a contradiction.
Nothing on this page holds up a tick.

Where a receipt links the page, the app's receipt view opens the same records on a click, and reads a command's output only when you ask for
it, a portion at a time, from the session that ran it. That works on the computer that ran the
session while the host still keeps it; anywhere else the view says the output is not available, and
the page's own lines still read.

| Host | What it reports |
| --- | --- |
| Claude Code | Each shell command, a failed one with its exit code. |
| Cursor | Each shell command, and a failure as its own event. |
| Codex | Each shell command, with an exit code where its payload carries one; otherwise `unknown`. |
| Antigravity | No per-command result: no page is written. |

## Token usage is measured by the runtime

The hooks read the host's records and write a Tokens table and a Time table at the top of the
item's receipt at its tick. The agent does not estimate its own consumption. Accounting boundaries follow ticks: work
between two ticks belongs to the item closed by the second, including its verification. This is
useful attribution, not a profiler of individual edits. Cursor reports usage once per agent turn, and a
turn that covers several items is one shared reading: each of their receipts lists it once, their
own figures read `not attributable`, and the index counts it once.
Duration is working time first: wall clock minus pauses the runtime recorded (owner stop, Esc, a
usage-limit wait, a session that ended and was revived). A pause ends when work is next seen,
which is the first tool call after it or the next mark. The wall span, the pauses, and the from/to
times stay listed so the subtraction is checkable. When several sessions worked at once, the index also
says how long they worked in all and how many ran together. The index Usage column lists input, cache write,
cache read, output, and reasoning. Time lists working and paused time; the totals row sums both.

| Host | Measurement source | How to read the figures |
| --- | --- | --- |
| Claude Code | Session transcript, and the transcript of each subagent that works an item, charged to that item | Repeated response records are deduplicated. Cache reads and cache writes are separate from input. |
| Codex | Rollout token counter | Cached input is taken out of input and listed as cache read; reasoning is already included in output. |
| Cursor | IDE stop payload, once per agent turn | In the editor, input includes the cache figures, which the app takes out again when it adds up usage; on the command line they are separate. A turn covering several items is shared, not split. Reasoning and subagent usage are not reported; recovered CLI segments have no per-turn usage source. |

Input, output, cache reads, cache writes, and reasoning retain their names and host-specific
meaning. Missing measurements are marked `unavailable`. Recovery, model changes, and counter
resets open new segments instead of subtracting incompatible counters. Totals are not added
across hosts, and tokens are never converted into an estimated price. Usage already spent before
the shift began is excluded from its accounting.

### One section per item, one row per session

Each item receipt has one Time and Tokens section, rewritten in place at every checkpoint and tick.
Its **Sessions** table has one row per session that worked the item: the shift, the host and model,
from and to, working and paused time, the tokens in the host's own fields, and how it ended
(`ticked`, `paused`, `switched away`, `blocked`, `stopped`). When none of the item's sessions holds
a token figure, the Tokens table is one line and the Sessions table leaves those columns out; a
figure in any dimension draws both tables in full. A restart, a Reset, a revival or a host
switch opens a new row. The **Total** row is the item's figure, and the index, the morning receipt,
Archive and Status all read it. Reset keeps an open item's spend, so the next Start continues the
same total.

When the next session on an item runs on another host or model, the section gains a **Handoffs**
block, and the shift log gets the same line. It names the item, the host and model before and after,
the local time, and what the outgoing session left: its commits on that item and its last progress
note. Receipts written before this layout keep reading correctly: stacked per-session blocks are
summed, and a cumulative newest block is not added to the blocks it already contains.

### Times are in your time zone

Every time a person reads — the Sessions table and spans, the morning receipt, the shift log, the
`STOP` reason, decision files, the parking lot, snag files, the snag log, and Status — is in the device's local time with its
offset, for example `2026-10-08 07:12 (UTC+04:00)`, and reads the same on POSIX and native Windows.
Fields the runtime parses back (markers, the lease, policy provenance, evidence records) stay in UTC
or epoch seconds.

## Choose when progress updates appear

Receipts default to progress updates after 20 minutes of work on an item. You can choose:

- **Time:** update after the configured minutes.
- **Tokens:** update after the configured token threshold; fall back to time when no counter is available.
- **Either:** update when either threshold is reached.
- **Completion only:** write the finished receipt without intermediate updates.

The runtime checks the cadence when a tool returns, so it does not interrupt a running command.
These thresholds control how often the progress paragraph is refreshed; they never stop work. To
limit what one item may spend, give it a [budget](item-budgets.md#item-budgets).

The settings are `receipts.progressMode`, `receipts.progressMinutes`, and `receipts.progressTokens`.

Three settings each control one thing, and any combination works:

| Setting | Controls |
| --- | --- |
| `receipts.usage` | Token counts. `when-available` reads the numbers your host exposes; `off` records none, and the receipt and index say `off`. |
| `receipts.duration` | Working time. `on` writes the Time table and the Sessions working column; `off` writes neither, and they say `off`. |
| `receipts.progressMode` | When a progress update is due, whatever the other two say. `tokens` and `either` use the time cadence while token usage is off or the host reports no counter. |

Usage off with duration on keeps the Time table; duration off with usage on keeps the Tokens table;
with both off the item is still ticked and its sessions still recorded. `off` means you turned a
measurement off, and `unavailable` means the host did not report it. See
[Owner knobs](knobs.md#shift-handoff-and-archive) for the exact settings.

## Evidence

An item that asked for [evidence](evidence.md#evidence) gets an `## Evidence` section in its receipt.
Short evidence sits inline; screenshots, recordings and data go in a folder beside the receipt and
are linked from it. Evidence that could not be produced reads `unavailable — <reason>`.

## Receipts and the morning receipt are separate switches

`receipts.enabled` controls the item files, the index and usage measurement; `handoff.enabled`
controls the morning receipt, which is still written into `receipts/`:

- **Both on** (the default): item receipts, the index, and the morning receipt, linked from the
  index.
- **Receipts off:** the morning receipt alone. No item receipt or index is written and no usage is
  measured, so the page has no Time and tokens section, its items are not linked, and Review first
  lists each commit on its own line.
- **Handoff off:** item receipts and the index, with no morning receipt.
- **Both off:** nothing under `receipts/`.

In every case the work contract, the shift log, the decision files, the parking lot, the snag log,
the evidence ledger and the archive are kept.

## Keep the receipts useful after the shift

Review the actual outputs and checks alongside the receipts. When you [archive the shift](archive.md#archive-and-continue),
every receipt is filed with the shift's folder, the timeline and the index included, and links are adjusted for
the new place. A paused shift keeps its receipts with it, so Start goes on in the same files. An unfinished item
of a shift you file for good becomes a draft that links to its receipt.

[Review the underlying evidence](evidence-capabilities.md#reviewing-a-shift) ·
[Choose the next shift](shift-modes.md#shift-modes) · [Documentation index](README.md#documentation)
