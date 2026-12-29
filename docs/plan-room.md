# The plan room

The plan room is where you and the agent design a shift before anything is built. Open it with
`/nightshift:plan`. While it is open, the agent reads the code, its
tests and history, searches, browses and asks you questions, but it cannot change your project:
its edit tools write only the plan's own files, and `git commit`, `git push` and `git tag` are
blocked. The room belongs to the conversation that opened it. Every other conversation in the project
keeps working normally, starts shifts, and can open a room of its own.

## One folder per plan

Each plan is its own folder in `.nightshift/plans/`: a complete punch list with its own contract, checks,
notes and items, beside its discussion and the record of who proposed and approved it, so plans never mix.
A plan may begin under a working title; its folder takes the title's name when you leave the room. When you enter the room, the agent lists your
plans with their open items and asks whether to continue one or start a new one. A new plan takes
the name you give it and starts from a plan contract of the catalogs with no checks; the agent writes
the plan's own contract and checks with you, so nothing carries over from the last shift. When the
catalogs hold more than one plan contract or plan item template, you pick which, with the ones in
use already chosen; with one each, nothing is asked. How the shift works (its questions, checks and
length) is the plan's settings, kept beside it and never in its text. When the catalog profile
has changed since the plan took its copy, the plan page shows a note that opens Review.

Prepare as many plans as you like. `/nightshift:start` offers them by name, and the one you pick
[becomes a shift](shift-lifecycle.md#a-shift-from-plan-to-archive): its whole folder moves, once. The next one
waits its turn. The drafting table stays for loose items you want to keep for later.

## Design the work together

Bring a feature, a refactor, a bug, or a whole backlog. `/nightshift:import-issues` stages
specific GitHub issues as drafts, with their text as quoted source.

The agent reads before it asks: it opens the files, tests and history the question touches and
names paths and lines. For each decision that matters it lays out two or three options with what
each costs and buys, and says which one it would pick and why. A flow, a state machine or a
component boundary can come back as a diagram. When the discussion moves on, the decision is
restated in one line so it is not reopened by accident.

Saying "just build it" does not leave the room. The agent tells you the room is still open and how
to leave it.

With nobody to discuss with, no room opens. A headless or scheduled run, or an agent you tell to
decide everything and ask nothing, writes the plan, notes the choices it made for you and why, and
stops there. The plan waits for your review, and it can be started at any time.

## Skills for a planning conversation

**Plans → New plan** in the app asks for the skills of the shift, whichever way you begin: add any of
[your skills](characters.md#skills), or **Import** one you do not have here yet. A profile chosen for
the plan brings the skills it holds; the ones chosen here come after those, each skill once. A waiting
plan that takes a profile later, including at Start, gets those skills the same way: skills already on
the Coordinator's line stay, one switched off by hand stays off, and choosing another profile does not
take skills off. They are written on the plan's `- Main:` line, so the shift's Coordinator has them
while it works. An agent you
plan with has them in the conversation too, and the light bulb beside the message box changes the ones
of that conversation alone. They work with every agent, beside what the plan room asks.

The agent gets each skill's instructions with your next message, and is told when you take one off. Where
a skill says to write a plan of its own, to commit or to build, the agent writes what you agreed into the Nightshift
plan instead. The choice belongs to the conversation: it is there when you open it again, and a conversation
carried on from an earlier message keeps it.

## The planning discussion

Every decision lands in the plan's own notebook, `discussion.md`, as the conversation moves: where the
discussion stands, what was decided and why, the options rejected with the reason, and the
questions still open.

```text
- **Session export** · open since 2026-11-14 09:12 (UTC+04:00)
  - Where we are: export format agreed; next, how a partial export reports itself
  - Decided: stream rows instead of buffering — exports reach 2 GB
  - Rejected: buffering the rows — tried on the 2 GB export; 6 GB of memory at its peak, read from the process monitor; the server has 4 GB · conditional, while the server stays that size
  - Open: does an export include archived rows?
```

Compaction, a closed tab or a new day loses nothing. The next time you open the room, the agent
reads the discussion first and picks up where it left off.

A rejected option is kept with what was tried, the measured result, how it was measured and why it
stopped. Its reason is marked open (weak or out of date), conditional (true only while something named
holds) or closed (clear and proven). Only a closed reason stops a new try: the agent proposes such an
option again only with new evidence, named next to the original reason.

Before the first approach for a question, the agent searches what earlier shifts and plans of the project
decided, tried and rejected on it, the condensed history included, reads only what touches the question, and
tells you what it found.

## Ask several models about a plan

On a plan's page, **Plan together → Start a council** puts the same question to several agents. Pick an agent and
a model for each participant, and give each a name, a character or a group if you like. They know each other by those names
alone, `Participant 1` where you give none; only you see which agent and model is behind each. Every participant
has its own conversation, which you can open.

They first answer alone, so nobody follows the first voice. Then each reads what the others said and keeps or
changes its answer. **How the council works** sets how long they discuss, whether they answer together or in turn,
which decisions they must leave to you, who may change the plan and who checks the change, and how many tokens a
participant may use.

Under each message you choose what they do with it: answer, find problems, check the facts, compare the
answers, or change the plan. It goes to everyone, or to those you name with `@`. **Write my decision** keeps what
you decided beside the answers, and the participants work from it afterwards.

## Stress-test the plan

When you enter the room, the agent asks once what you want to plan and whether you want any of these
for it. Pick any, all, or none; with none, they never come up again unless you ask. A profile that
already answers brainstorming, evidence or review is not asked again; you can still change the
answer. Whatever you pick is applied as the work takes shape: evidence and edge cases on each item
as it is drafted, research when an open question needs it, the ordering check once there are several
items, and the pre-mortem when the list is nearly complete. Every line an option proposes is yours
to keep, edit or drop.

| Option | What you get |
| --- | --- |
| **Evidence lines** | An `Evidence:` line on each item naming what you will open to judge it: screenshots at named widths, before-and-after figures, a schema diff. Suggested from the [evidence catalog](evidence.md#the-evidence-catalog). |
| **Edge-case pass** | WHEN/THEN lines for the cases each item can meet, drawn from the shipped packs, among them concurrency, environment, failure partway through, untrusted input, security, state a later session will read, dates and times, numbers and money, and data pipelines. Your own packs are used first. |
| **Pre-mortem** | The agent answers "this shipped and failed a week later: why?" with two to five failure stories, each naming what broke, for whom, and what would have caught it. Each story you keep becomes a WHEN/THEN line, a new item, or a recorded non-goal. |
| **Ordering and risk check** | The item whose failure would break the most others, such as a shared contract, a data shape or a migration. The agent proposes moving it first or adding a checkpoint item right after it that proves the contract. |
| **Research** | Cited research on the questions the plan actually has, from the sources you name. Every source the plan relies on is cited in its design notes. |

The same question asks whether any item deserves a competition of several candidates: one where the best way is
not clear ahead of time, or where a wrong result costs the most. For each item you name, you say
how many candidates, on which hosts and models, whether they are built all at once, in groups or one
after the other, who judges (the Coordinator, one or more agents, you, or you after the others), and how
the winner is found. The plan marks the item:

```text
  - Candidates: 3, all at once
    - claude model <name>
    - codex
    - cursor model <name> effort high
  - Judge: claude model <name>; codex; cursor model <name>
  - Judging: majority vote
```

The plan's page in the app sets the same: the candidates, who builds each, the Judges and how the winner is
found. An item you do not mark is built once. [Competitions](agents.md#competitions) explains the three ways to judge
and what happens when nobody wins.

The question also covers [who builds and who reviews](agents.md#say-who-works) each item, and which of your
[characters](characters.md#in-a-shift) an agent acts as.

Your answer is recorded in the discussion, so the question is never repeated for the same plan.

## Size it from your own history

As the list nears completion, or when you ask, Nightshift reads the working time and token totals of your past
receipts and estimates the drafted items: a figure per item, a total, and a suggested deadline. The estimate comes from your own shifts, never from a generic table. Until
there is enough history, it says so.

Most items need no limit. For an item with a real chance of getting stuck, such as an open-ended
investigation or a failure nobody has reproduced yet, the agent offers a
[budget](item-budgets.md#item-budgets) and says why: a soft limit, where it is told to finish, and a
hard limit, where only wrap-up is allowed. You decide whether to take it.

## What gets written

Planning is continuous. The agent drafts an item as soon as the discussion settles it, writes it to
a file of its own once you agree with it, and edits it in place when the discussion changes it, saying
each time what it wrote. Nothing reaches the plan that you have not agreed to. The plan's notes sit
in a `## Plan` section at the end of its `contract.md`:

```text
# Punch List — Stream session exports

…your contract and checks…

## Plan

Why: exports over 500 MB time out and users lose the download.
Scope: the export endpoint and its CLI command.
Non-goals: archived rows; a background job queue.
Design notes: stream rows; a partial export ends with an error trailer.
Record: `discussion.md` — Session export
Estimate: about 1h 40m and 3.1M tokens for 2 items
```

Each item is a file of its own beside it, such as `items/01-stream-the-export-endpoint.md`:

```markdown
# 1. Stream the export endpoint.

- [ ] Done

- Replace the buffered writer with a row stream.
- Done when:
  1. WHEN an export has 3 million rows THEN memory stays under 200 MB
  2. WHEN the database drops mid-export THEN the file ends with an error trailer
- Budget: soft 45m / 1.5M tokens, hard 1h 15m / 3M tokens
- Evidence: peak memory before and after for the 3-million-row fixture
```

The plan's `README.md` links the contract and every item, so you can read the whole plan by following the links.
Items come in dependency order, each a title and what you want, with a done made of behaviour
someone could observe and a test could fail on. The commands every item must pass are the plan's
gates. An item takes the parts your plan item template lists. The shipped one, Recommended under
Plan items on the Catalogs page, is the title and what to build. Copy it there and add more parts,
such as `Verify:` or `Commit:`, and your copy is the one in use: the item form shows the `Verify:`
and `Commit:` parts it lists. The form always offers evidence: one or more kinds from the evidence
catalog, words written by hand, or both. It also holds the item's budget as time and tokens, the
receipt it is written up with, and its priority. Before you start the plan, the plan room names any item
whose done names nothing observable, a part your template lists that an item leaves out, an
`Evidence:` that names nothing, or a `Budget:` that does not parse. It refuses
nothing: whether to start is your call.

## Review the last shift

When a shift has run since you last planned, the room opens with what it left for you: the morning
receipt, the receipts index, each parked decision, each snag without a disposition, and every item
still open or stopped at its hard limit. What a filed shift left open is there too. The agent walks you through them one at a time. A parked
decision gets your answer, a snag gets its disposition, and work to redo is drafted for the next
shift. The punch list stays yours to edit.

A plan made from that review is named `Follow up - <the shift's name>`, and what the same review adds
later goes into it too. Going through all open decisions and snags, of no one shift, makes a plan named
`Cleanup <date>`. A name you give is used as you gave it.

## Leave the room

Only you close the room. In the conversation that plans, type `/nightshift:plan-exit` to leave, or
`/nightshift:start` to leave and start the shift in one step. From any terminal, `ns plan-exit` works on
every host and closes every open room of the project.

How the room holds the line, binds to one conversation, and reads your exit on each host is in
[How Nightshift works](how-it-works.md#the-plan-room).

---

[Evidence](evidence.md#evidence) · [Item budgets](item-budgets.md#item-budgets) · [Documentation index](README.md#documentation)
