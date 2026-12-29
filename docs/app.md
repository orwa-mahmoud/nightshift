# The app

The app shows the same records the plugin writes, for all your projects in one place: plans, shifts,
receipts, decisions and history. It is optional, runs on your computer, and changes a project only through
the `ns` commands.

## Open it

Ask the agent to open Nightshift, or run one of these in a terminal.
[Terminal controls](commands.md#terminal-controls) has the one line that gives your terminal `ns`.

```bash
ns ui
ns ui --project ~/code/harbor
ns ui --plan "Night Work"
```

It opens your browser at your projects, from whatever folder you run it in, at the project you name, or at a
waiting plan of the project named or of the folder you are in. A project you name that the app does not list yet
is added. Opening a page starts no work.

One app serves every project and every agent. When it is running already, `ns ui` opens that one and ends.
When none runs, the command becomes the app and stays until you stop it. An agent that is answering then goes
no further than the command it is running, and its conversation says, once the app is open again, that the
reply broke off. A message you send there before that command has ended waits for it, then goes.

The link it prints signs one browser in, once, so keep it to yourself; run `ns ui` again for another. The
browser gets a session of its own, which the page keeps and sends to this app alone, and which ends when the
app stops. The app's key never goes to the browser, and no cookie is set, so a page another program serves on
this computer cannot use your sign-in. The command also prints the key itself, for an agent that calls the
app's catalog over MCP: anyone who has it can use the app until it stops.

When an app of another version is running, the command says so and leaves it alone: close that one, then run
the command again. `--no-open` prints the link without opening the browser, `--port` picks another port, and
`--isolated` starts a separate app that later starts do not find, for tests. One app runs your
schedules: a separate one leaves them alone unless you add `--schedules`, and then runs them
only while no other app does.
[Install](install.md#the-apps-screens) covers the app's screens and their updates.

## Where things are

A project opens on its own pages: **Plans** holds the work that waits for Start, **Shifts** every shift that
is not archived yet, paused and finished ones included, **Archive** every archived shift, **History** what
the summarized ones delivered and the decisions still in force, and **Usage** time and tokens by shift and
by model. The plans are listed newest first, each with the date it was made; a plan that records no date
shows the earliest its files still have.
Under **Shifts**, each shift's card and table row say how many of its decisions wait for you and how many of
its findings are open. A shift's page has its items, receipts, decisions, messages, findings, shift log and
timeline, [what it uses of the
computer](#what-a-shift-uses-of-the-computer), and **Stop the shift**. **Evidence** shows every picture, clip and
other file the shift kept, under the item it belongs to, a before and after beside each other.
An item opens at its **Plan**: what its list asks for, each section under its own name, with those your
[plan item template](knobs.md#catalogs) adds, and who the plan has build, review, judge and take over the
item. It says whether the item has not started, runs or is done. It leads to its receipt, which says what was
done, and the receipt leads back.

In **Shifts** and **Archive**, a shift's card and table row say when it started and, once it no longer runs,
when one of its agents last worked on it. A shift that never started shows neither. The sort button orders
both lists by **Started** or **Last active**, the newest first until you choose the other order.

**Usage** in the main menu adds up working time and tokens across every project, by project, by model and,
once two people have started shifts, by teammate. The period, project, teammate and model behind the filter
button narrow all of it together.

**Storage location…**, in a project's menu, names the folder that holds the project's records and what chose it.
There you rename or move the folder, start fresh in an empty one, or use one that already holds records. The app
shows what would happen before anything changes. A project whose folder is not there says so on its card and
its page, with the buttons that put it right. The command is
[`ns records-folder`](setup.md#keep-the-records-in-another-folder).

**Remove project…**, in the same menu of the project's card on **Projects**, takes a project off the list and
leaves every file where it is, or deletes its Nightshift files too. Before anything is deleted the app names
the folder, counts what is in it, points out the worktrees whose work is saved nowhere else, and asks you to
type the project's name. A shift at work is stopped first. The project's own files, its Git branches and any
other folder with records of the project stay. An agent can read what would go; only your own click deletes
it. The command is [`ns purge-workspace`](commands.md#terminal-controls).

The **More actions** button at the top of a page holds what you can do on that page, or on the tab of a
project you are on: **Plans** starts a conversation that plans work or runs a plan, **Shifts** one that
reviews a shift. Tick cards in a list, and the buttons for the ones you chose appear above it.

**Several chats can be open at once.** A conversation opens beside the ones already open. Drag a panel by its
top bar, or pull its edges and corners; each panel keeps its place and size. Collapsing a panel only puts it
away: the conversation goes on. In a narrow window one shows at a time, with the names of the others above it.

**What an agent was told** is behind the list button of a conversation and of a live shift: its instruction
files, saved memories and skills, and what Nightshift added, each with its text, to change or delete where it
is yours. **Look for overlap** there has an agent you choose read those texts, or those of every agent in the
project, and say what is said twice, contradicts or is out of date. It only reads. Each edit it proposes is
made when you accept it, and not at all once those lines have changed.

**What Codex may do without asking** is Codex's own setting, in a conversation and in a council alike. At full
access (`approval_policy = "never"` with `sandbox_mode = "danger-full-access"` in Codex's `config.toml`) it runs
its commands without a request. Below that it asks about each command, and the request names the setting and the
file to change it in. Giving full access counts from the next command, also in a conversation that is open;
lowering it counts from your next message.

The filter button beside the search narrows the list, and carries a dot while it does. Every active filter is
named above the list, the ones a page opens with included, each with a button that removes it; **Clear all** removes
them all and shows everything. In a table, press a column's header to sort by it, and again to turn the order
round. The sort button holds the same choice. On **Decisions** it also groups the list, and a press on a group's
heading closes or opens the group.

**Your name** is in **Settings**, under **The app**: the name on every decision you answer, receipt you
review, plan you record and shift you start. While it is empty, Git's name is used and shown there. Name your
computer too when you work on more than one: your records then read `Ada (laptop)`, and Usage and the filters
still count one person. Both are yours for every project and are never written in one. The command is
`ns person`.

**Catalogs** are one set for every project, and a change on their page is for all of them. What one project keeps
for itself is under **Catalogs** in that project, where changing an entry asks whether it is for all your
projects or only this one. [Catalogs](knobs.md#catalogs) says what is read first.

**Profiles** are in **Settings**. A profile sets only the sections you pick: a plan item, a plan
contract, a receipt, a morning report, permissions, when the checks run, the checks, and what is
kept from the agent. A section it leaves out stays as the project has it. A project uses the
profile chosen for it, and a plan can choose another. Where a profile is chosen for a new plan, and
where a shift is started or gone on with, the app shows the profile in use and what the shift may do
(sudo, containers, global packages, daemons, external services), each with who says so. `ns start-shift`
says the same in its `ok may-do` line.

A profile you keep in your own folder is not in your teammates' clones. When you choose one for a project
that shares its catalogs through Git, the app says so and offers to copy it to the project, with the
templates and checks it names that only you have. Left alone, it is used as it is.

**Archive**, on a finished or paused shift's page, card or table row, moves it whole to the Archive. The
window names each unfinished item and open decision, and nothing moves until each has a choice. An item moves
to Drafts, or is closed as **Already done** or **Not needed**, which its shift then shows. A decision stays
open in the project, or you answer it right there. Open findings go to the project's findings. Choose several
shifts in **Shifts**, or use **Archive all finished** in its menu. A shift at work shows the button disabled
until it is stopped. The command is `ns archive-receipts --carry-forward`, with
`--close <item>=already-done` or `=not-needed`.

### Programs that run from a shift's worktrees

A dev server or a database that was started in a worktree goes on running after the agent that started it.
**Running now**, on the shift's page, lists each one with its address: **Open** shows it in the browser when it
answers with a page at `/`, `/ui/`, `/app/` or `/docs`, and **Shut down** closes it with everything it started. While the shift is at work, Shut
down asks first. A program that does not close is ended at once only when you say so. Agents, terminals and
other applications in the folder are named without a button.

The Archive window lists the same programs. It also names the files that are only in the shift's own worktree
and its commits that are on no branch. For each such folder you choose to archive and keep it, or to shut the
program down, delete the files and put the commits on a branch named `kept-<commit>`. With nothing found, the
folder goes without a question. A folder that stays is listed on the archived shift's page.

Programs in a Docker container are not found. On Windows the system does not say which folder a program runs
from, so none is listed there.

In **Archive**, a summarized shift's card says **Summarized** and opens its summary. When that summary
covers every item the shift completed, the card says the original records can go, that the summary stays,
and how much room that frees, with **Delete records**. When the summary leaves an item out, the card names
it and offers no delete of the records. **Delete logs** is a choice of its own and needs no summary: it
takes what the agents' programs printed, and every receipt, decision and other written record stays. Both
show the exact files first and delete only after you say yes. The card stays either way: with **Records
deleted, summary kept** and the link to the summary, or as it was, without its logs.

When an agent asks for a longer shift or another rule, its page shows the change with **Accept** and
**Decline**. Nothing changes until you accept. [Which messages count](shift-lifecycle.md#which-messages-count)
explains why it asks.

## What a shift uses of the computer

**Computer use**, on a shift's page, shows the memory a shift takes, the processor cores it keeps busy, the
disk its folder and worktrees fill, and its agents at work. Each has the figure now, the highest one with its
time, and a line over the whole shift. The first figures come within a minute of work, and they stay when the
shift ends and after it is archived. The command is `ns computer-use`, and an agent in the app's chat reads
the same figures.

Only what belongs to the shift counts: its sessions, every command they start, its agents and its watchman.
Another project's sessions and other programs never do. Memory that several programs share is counted once. A
figure marked **at most** comes from a record that counted it in each of them, so the shift took less. The disk is what the files take, and a file the disk shares
between two copies is counted in each. A shift that works in the project's own folder has no worktree: its disk
is marked **records only**.

- Agents that work inside one session are counted, and the page says that their memory cannot be told apart
  from the session's. Claude Code keeps a record of them; on another agent's program only those the shift
  was told of are counted.
- A sample is taken about every half minute. A process that starts and ends between two samples is missed,
  and so is one that detaches itself from its session, as a server left running in the background does.
- With no [watchman](how-it-works.md#recovery), samples come with the agents' tool calls, so
  one long call leaves a gap.
- The disk is measured about every ten minutes, less often when that takes long, and at the end of the shift.
- **Could not be read** stands for a figure the system does not tell. The shift goes on. The memory and the
  processor read so in a conversation whose process Nightshift cannot tell from the others of its program.
  When that held for a part of the shift, the memory is marked **read only part of the time**, since a higher
  moment may be missing.

**Computer use**, in a project's Usage, shows the whole project: what its running shifts use together, the
disk its Nightshift folder fills with every worktree, and the highest figures of each shift. While none runs, the cards show the most that one shift took. Under them
it says how many shifts have no figures, and when the recording began. The list of
projects shows what the running shifts of each use now. The command is `ns computer-use --project-total`.
When one running shift does not tell a figure, the project's is not told either: the rest would read as all of
it. The project's disk is measured only when someone looks, at most every ten minutes and beside the answer,
so the first look has none yet.

**Storage**, on a project's Health page, shows the same figure: the total, its colour, and the four parts
(worktrees without their build output, build output inside them, agents' logs, and records), with when it
was measured. A first look says it is being measured, and the page asks again until the figure is there.
A folder that could not be read says so. Each large part has a tip and, where something already clears it,
its button: **Clear it** for build output, **Archive it** on a finished shift that is not archived, **Remove**
on a [worktree an archived shift left](agents.md#what-archiving-leaves), which names every file that would be
lost before it goes, and the Archive's **Delete logs** for logs. **Clear it** removes only what a
build or an install makes again; evidence, reports and results in the same folders stay, and it names them.
Nothing in a worktree is cleared while its shift is at work or a program is in it.
Nothing is removed without the click. On **Projects**, a project over a limit shows a small badge with the
total and words for the colour; under both limits it shows nothing. The limits are
[`disk.warnAt` and `disk.alertAt`](knobs.md#how-much-room-the-nightshift-folder-takes).

The record is one small file in the shift's folder. A long shift's older samples are joined, and the highest
of each figure is kept. To record nothing, turn off **Record use of the computer** in the settings, for a
project or for one shift: [`shift.recordComputerUse`](knobs.md#shift-handoff-and-archive).

## The 3D Floor

**Show on the floor**, on a shift's page, draws the shift as a room. It only watches: nothing on the Floor
changes what an agent does, except the controls you open by clicking the Coordinator.

| You see | It means |
| --- | --- |
| A desk | One item in hand. Its Builder, Reviewer, Judges or Coordinator sit around it, each with a role and the character it acts as |
| The paper on the desk | The item's work. A red pen marks findings, a stamp an approval, and the Coordinator collects it once it is merged |
| Numbered papers and a board | A competition. Votes open only after every candidate was presented, and the trophy comes with the final verdict. A ranked vote shows each round, who left, and where the votes went. Where the Coordinator decides, the board shows what each Judge recommends, and no vote |
| A dispenser with a level | What is left of one subscription allowance, with its reset time when the host gives it. Tubes lead to the agents that draw on it |
| An agent by an empty cup | It waits at a usage limit |
| A grey cup with a question mark | Nobody said which allowance that agent draws on |
| A dim floor with everyone asleep | The shift is paused. The list says why, with what you said when you stopped it |
| The boards on the wall | The punch list and the parking lot |

Click a desk for its item, an agent for its page, or a lit decision to answer it. Drag to turn the
room.

**Live and replayed.** A running shift is followed as it happens. Move the slider, pick a moment in the list
or press **Play** to see any earlier one, at three speeds, and **Follow live** to return. The list names every
finding, approval, merge, vote, verdict and pause beside the agents that came and went. A filed shift replays
the same way, with everyone under the character they worked as then. **Follow action** moves the camera to
what happens.

**Without motion, or without 3D.** The lists beside the room say everything it shows in words: who works on
what, each review and vote, the allowances and every moment in order. They work in a browser that cannot draw
the room. With **Motion** set to **Reduce** in Settings, or reduced motion on in your system, figures and the
camera stand in their place and each scene shows how it ends.

**What it cannot show.** The Floor draws what the records hold. A shift from an earlier version has no
findings, votes or allowances to replay. Claude Code reports how much is left only to the sessions Nightshift
starts in the background or the app runs, and Cursor and Antigravity report no level at all: their dispenser
says it is not known. An allowance is the whole account's, so other work on the same account moves it too.

---

[Install](install.md#install) · [Receipts and token usage](receipts.md#receipts-and-token-usage) · [Documentation index](README.md#documentation)
