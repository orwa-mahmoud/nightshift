<div align="center">

# <img src="plugins/nightshift/assets/nightshift-logo.png" alt="" width="56" align="absmiddle"> nightshift

<p align="center">
<strong>The human-first home for you and your AI agents.</strong><br>
Your plans, shifts, decisions, receipts, tokens and computer use stay in front of you, in one app that is easy to check and easy to remember. No marathon chats to scroll through. No pile of long markdown files.
</p>

```sh
npx nightshift-agents@latest
```

For Claude Code, Codex, Cursor (Grok Build) and Antigravity

[![OpenAI Plugin Directory](https://img.shields.io/badge/OpenAI-Plugin_Directory-111111)](https://chatgpt.com/plugins/plugins_6a7c58f65d708191b3a705a8625baffe)
[![HOL Guard](https://img.shields.io/endpoint?url=https%3A%2F%2Fhol.org%2Fapi%2Fregistry%2Fbadges%2Fplugin%3Fslug%3Dorwa-mahmoud%252Fnightshift%26metric%3Dtrust)](https://hol.org/registry/plugins/orwa-mahmoud%2Fnightshift)
[![Coverage](https://codecov.io/gh/orwa-mahmoud/nightshift/graph/badge.svg)](https://codecov.io/gh/orwa-mahmoud/nightshift)

<a href="https://trendshift.io/repositories/95784"><img src="https://trendshift.io/api/badge/trendshift/repositories/95784/daily?language=Shell" alt="Trendshift #10 Repository of the Day in Shell" width="250" height="55"></a>
<a href="https://trendshift.io/repositories/95784"><img src="https://trendshift.io/api/badge/trendshift/repositories/95784/weekly?language=Shell" alt="Trendshift Repository of the Week in Shell" width="250" height="55"></a>

</div>

<table>
<tr>
<td width="50%" valign="top">
<p align="center"><strong><a href="#plan">Plan</a></strong></p>
<p>Take your plan further. Before the first write, bring the <strong>hard questions</strong> into the <strong>plan room</strong>. <strong>Compare approaches</strong>, <strong>set the boundaries</strong>, and <strong>choose the evidence</strong> for each task. Record decisions and a <strong>clear definition of done</strong> so your agent carries the agreed plan into execution.</p>
</td>
<td width="50%" valign="top">
<p align="center"><strong><a href="#execute">Execute</a></strong></p>
<p>Step away while Nightshift keeps your agent on the job. You choose when to start. It <strong>keeps your agent working</strong> through the <strong>punch list</strong> until <strong>every item is checked off</strong>. Decisions don’t block progress. The agent picks a default answer and records it in the <strong>parking lot</strong> for you to review.</p>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<p align="center"><strong><a href="#orchestrate">Orchestrate</a></strong></p>
<p>Hand independent items to <strong>Builders</strong> that work <strong>side by side</strong>, each in <strong>its own worktree</strong>, on Claude Code, Codex, Cursor or Antigravity. A <strong>Coordinator</strong> merges, checks and ticks their work, and a <strong>Reviewer</strong> can read each finished item. One shift finished <strong>31 items in 11h 36m instead of 39h 50m</strong>.</p>
</td>
<td width="50%" valign="top">
<p align="center"><strong><a href="#review">Review</a></strong></p>
<p>Get reviewable results, not a marathon chat. <strong>Each item gets its own receipt.</strong> See what the agent <strong>delivered</strong>, what it <strong>tried and rejected</strong>, and which <strong>checks ran</strong>, alongside <strong>evidence</strong>, <strong>duration</strong>, and <strong>token usage</strong>. Decisions come back with <strong>the default chosen and why</strong>.</p>
</td>
</tr>
</table>

[![The Projects page of the Nightshift app: each project's planned shifts, waiting decisions, open findings and size on disk](docs/assets/app-projects.webp)](docs/assets/app-projects.webp)

[![Timeline of a 31-item shift: Claude Code (Opus 5.5) coordinating and Cursor (Grok 4.7) building up to 15 items at once, 11h 36m instead of 39h 50m](docs/assets/parallel-shift-timeline.svg)](docs/assets/parallel-shift-timeline.svg)

[![A finished shift in the app: 39 of 39 items done in 5 hr 25 min, who worked it, each item's time and tokens, and what to review first](docs/assets/app-shift.webp)](docs/assets/app-shift.webp)

[![A decision in the app: the question, the default the shift used, and the answers a person can give](docs/assets/app-decision.webp)](docs/assets/app-decision.webp)

## Shipped with Nightshift

**Nightshift built Nightshift.** Its initial shift produced the plugin’s clock-out gate, hooks, and commands. The build record pairs the original punch list with the commits. A later Codex shift completed **11 maintenance items** on one branch, with **one commit per item**, and shipped in **v0.9.2**. [Original build and commits](examples/self-build.md) · [Maintenance receipts](examples/codex-hardening-shift.md) · [Merged PR #53](https://github.com/orwa-mahmoud/nightshift/pull/53)

**Two agents worked the same plan.** When the Claude Code session ran out of allowance, the maintainer stopped it. **Ten minutes later**, Cursor resumed on the same branch with the same punch list. The shift spanned **45 elapsed hours**. After review and further fixes, the maintainer merged **67 commits** and closed **57 issues**. [Handoff timeline](examples/adapttable-continuity.md) · [Merged PR #353](https://github.com/orwa-mahmoud/adapttable/pull/353)

For a smaller shift, follow the **nine-item shift** that shipped inline editing and row grouping in **AdaptTable v1.2.0**. [Overnight punch list](examples/adapttable-overnight.md) · [Merged PR #75](https://github.com/orwa-mahmoud/adapttable/pull/75)

## Install

Run this command, with Node 22.22 or later:

```sh
npx nightshift-agents@latest
```

Nightshift opens in your browser. There:

1. **Add Nightshift to your agents**, once for each. On the **Agents** page, press **Install Nightshift** for Claude Code, Codex or Antigravity. For Cursor (Grok Build) the app shows the steps to follow inside Cursor. Codex also asks you to review and trust the plugin's hooks, and the app shows where.
2. **Choose a project.** Add its folder and set it up: a **Git repository**, or a plain folder for work that isn't code, such as a research report.
3. **Write your first plan**, by hand or with an agent.

It runs on **macOS, Linux, and Windows**, with no account, service or API key of its own. The command also installs the Nightshift **core**, checked against the SHA-256 the plugin pins. Run it again when Nightshift says an update needs a newer one. If you only use the plugin, close the app; the core is still needed. Without it, each new session says so once and the plugin's hooks stay out of the way.

To keep the app in a folder of your own, install it there, then start it whenever you want:

```sh
npm install nightshift-agents
npx nightshift-agents
```

To add the plugin to an agent yourself, use its own commands below.

### Claude Code

```text
/plugin marketplace add orwa-mahmoud/nightshift
/plugin install nightshift@nightshift
```

### Codex

```sh
codex plugin marketplace add orwa-mahmoud/nightshift
codex plugin add nightshift@nightshift
```

Then review and trust its hooks, with `/hooks` in the CLI or, in the Codex app, the **Review hooks** button (the hook icon in the message box) or **Settings → Hooks**.

### Cursor

Open **Customize → Add → From GitHub Repository**, paste `https://github.com/orwa-mahmoud/nightshift`, select **Import**, and install Nightshift from the imported marketplace.

### Antigravity

```sh
agy plugin install https://github.com/orwa-mahmoud/nightshift/tree/main/plugins/nightshift
```

[Installation and host support](docs/install.md#install)

## Your first shift

In Codex, type `$` and select the matching Nightshift skill, such as `$nightshift:setup` or `$nightshift:plan`.

Open the project you want to work on and run `/nightshift:setup`. Answer a few questions to set your preferences. [What Setup asks](docs/setup.md)

### Plan

Enter the **plan room** with `/nightshift:plan`, continue one of your **plans** or start a new one with a name, and describe what you want **in your own words**: a feature, a refactor, a bug, a whole backlog, or GitHub issues you stage with `/nightshift:import-issues`. Your project code stays **read-only** while the room is open, so the agent can't jump into implementing while you're still brainstorming. It reads the relevant code, tests, and history, explains what **each approach buys you**, and turns what you agree on into **punch list** items.

When you enter the room, the agent asks you once, up front:

- **Which plan:** continue one of your plans, or start a new one and name it.
- **How to brainstorm:** whether you want an **edge-case pass** for the cases each item can meet, a **pre-mortem** on how the plan could fail, an **ordering and risk check**, or **research** on the open questions.
- **Whether to suggest evidence:** proof that fits each item, picked from the **evidence catalog**, such as **screenshots at named widths** for a layout change, **before-and-after figures** for a speed-up, or **a sample request and the schema diff** for an API change. If you want it, you also choose whether a missing file is **hard-checked**, holding the item open until it exists, **only reported** on the receipt, or not checked at all.

Pick any or none. What you pick is applied as each item takes shape; with none, these never come up again unless you ask. Every suggestion is yours to keep, edit, or drop. As the list nears completion, Nightshift estimates **working time** and **token usage** from your past receipts. For an item likely to get stuck, the agent offers a **budget** in working time, tokens, or both, and says why. At the **soft limit** the agent is told to finish the item. At the **hard limit** it can only commit the **work in progress**, write the **receipt**, and move on to the next item. [Item budgets](docs/item-budgets.md)

Each plan is its own folder, a complete punch list with its own contract and checks, so plans never mix. Its `README.md` links the contract and a file for each item, so you can read the whole plan by following links. Each item is written to it as soon as you agree with it, and edited in place as the discussion moves. The plan's **discussion** keeps **decisions, rejected options, and open questions**, so a new day or a closed tab picks up exactly where you stopped. [Inside the plan room](docs/plan-room.md)

### Execute

When you’re ready, run `/nightshift:start`. If a shift has open items, the agent works those. Otherwise Start offers your **plans** by name, and any drafts, and the one you pick becomes a shift. Its folder moves whole, from planning to work to the archive. Prepare several plans, then start them one after another. [A shift from plan to archive](docs/shift-lifecycle.md)

A shift runs one of **two ways**:

- **Work a list.** The agent takes the agreed items one by one and the shift ends at the last tick. A deadline is optional and only caps it.
- **Work toward a goal until quitting time.** Run `/nightshift:hunt`, give it a goal and the hours, and the agent keeps working in complete units until the deadline. At quitting time it finishes the unit in hand and starts no new one.

You don't need a **backlog** to start. Nightshift ships **ready-made shifts**: **open-ended** ones (coverage hunt, defect hunt, product evolution, and your own objective) and **finite** ones such as dependency upgrades, vulnerability sweeps, flaky-test repair, accessibility repair, documentation drift, and release readiness. Pick entries yourself or let **Hunt** choose them for your goal, and review the composed shift first or run it directly. `/nightshift:quality` surveys tests, accessibility, dependencies, and other **quality debt**, and you choose what to **fix now** or **draft for later**. [Ready-made shifts](docs/shift-modes.md#ready-made-shifts) · [Shift modes](docs/shift-modes.md)

While the shift runs, `/nightshift:status` shows the open item, the deadline, parked decisions, snags, and whether the watchman is on duty. Decisions go in the **parking lot** with the default the agent used and its reason. Use `/nightshift:stop` to pause: the shift keeps its folder, worktrees and open items, and Start **resumes it in place**. Want it to go on longer, or to change a rule? **Say so** while it runs: *“two more hours”* is enough. `/nightshift:doctor` diagnoses the workspace and changes nothing. [Preparing for an unattended shift](docs/first-night-checklist.md)

### Orchestrate

Let a shift work several items at once by allowing Builders in the shift's contract, for example "use at most three Builders". The agent then becomes the **Coordinator**. It hands an item that touches different files, and needs nothing from the work in hand, to a **Builder** with `ns start-agent --item <id> --host <host>`. Each Builder gets its own **worktree**, branched from the Coordinator's commit, and a headless agent on a host you allow: **Claude Code, Codex, Cursor, or Antigravity**, or a CLI you add. The Coordinator keeps working, then merges each Builder's branch, runs the item's gates on the combined tree, and ticks the item when they pass. A merged Builder's worktree **leaves by itself**; its branch stays. One shift can work **several repositories**, with a branch and a worktree in each.

An item can name who builds it, who reviews it, and what takes over when that agent gets stuck, errors, or runs out of usage, in `Builder:`, `Review:` and `Fallback:` lines, each a host with an optional model and effort. When an item names a Reviewer, or the contract asks for a review of each finished item, a **Reviewer** reads the work where it is, before it is merged, with its receipt and evidence. It changes nothing, and the work goes in once its findings are settled. Where the best way isn't clear, ask for a **competition**: several candidates for one item, judged by the Coordinator, by **majority vote** or by **ranked voting**, with the final say yours if you want it. Any of these agents can act as a **character** of yours, with your own instructions and skills. Every receipt names who built and who reviewed its item, and the index draws the whole shift on one timeline, a bar per session in each model's colour. [Agents and competitions](docs/agents.md) · [Several repositories](docs/repositories.md) · [Characters](docs/characters.md) · [Receipts and the timeline](docs/receipts.md)

### Review

Open the **morning receipt** to see how the shift ended, which changes to inspect first, which **decisions** need your attention, and what the whole shift cost: **working time**, **paused time**, and **tokens**. Follow an item to see what the agent **delivered**, what it **tried and rejected**, which **checks ran**, any checks it couldn’t run, and the **time and tokens that item took**, session by session. Both come from the host’s own records, never the agent’s estimate. Prefer to watch? [The app](docs/app.md) opens every project in one place and replays a shift on its **3D Floor**. [Example receipts](examples/receipts.md) · [Reading the morning receipt](docs/morning-receipt.md) · [How usage is measured](docs/receipts.md#token-usage-is-measured-by-the-runtime)

[![An item's receipt in the app, with tabs for its evidence, decisions, findings, commands and usage](docs/assets/app-receipt.webp)](docs/assets/app-receipt.webp)

You choose the **evidence** and judge the result. For a layout change, open the screenshot and check the interaction yourself. For a performance change, compare the before-and-after measurements. With `check: block`, normal clock-out waits for the required evidence to pass its file checks. [Evidence options](docs/evidence.md)

[![An item's evidence in the app: the same screen before and after the change, side by side](docs/assets/app-evidence.webp)](docs/assets/app-evidence.webp)

Run `/nightshift:archive` to file a finished shift's whole folder, with its **receipts** and **evidence**. Open decisions and findings go to the project for the next shift, and a paused shift stays where it is. [Archive and continue](docs/archive.md)

[![The Archive in the app: finished shifts with their outcome, duration, agents' time and tokens](docs/assets/app-archive.webp)](docs/assets/app-archive.webp)

## What else Nightshift handles

| What you want to do | How Nightshift handles it |
| --- | --- |
| [Finish an agreed list](docs/how-it-works.md#the-work-contract) | The **punch list** lives on disk, so it survives **compaction** and new sessions. If the agent tries to stop with work still open, the **clock-out gate** sends it back to the list. |
| [Switch agents mid-shift](examples/adapttable-continuity.md) | The whole shift lives on disk, so moving between **Claude Code, Codex, Cursor, and Antigravity**, in any order, is just `/nightshift:stop` in one and `/nightshift:start` in the other. The new agent reads the **punch list**, **receipts**, **parked decisions**, **snag log**, and **shift log** and carries on, with nothing to re-explain. |
| [Keep the agent inside your rules](docs/how-it-works.md#mechanical-gates-and-owner-rules) | Deny **commands**, **protected paths**, **secret patterns**, or commits under the wrong **identity**. Hooks enforce them in **every permission mode**, fully unattended included. |
| [Keep your checkout untouched](docs/knobs.md#shift-worktrees) | A shift started from a plan gets its own **worktree and branch**, and so does every shift with `shift.isolation` set to `worktree`. Your checkout, index, and uncommitted edits stay as you left them. |
| [Recover an interrupted shift](docs/how-it-works.md#recovery) | A **watchman outside the session** monitors the shift and **resumes interrupted work**. If Claude’s API starts returning **500 errors overnight**, the watchman retries recovery and resumes the shift when the service responds again. **You can stay asleep.** It also handles crashes, stalls, and usage limits using your host’s recovery signals, carrying on from the **punch list and saved progress**. |
| [Start at a fixed time](docs/commands.md#start-at-a-fixed-time) | `/nightshift:schedule` checks that work is queued and that permissions won't stall a **headless start**, then prints the **launchd, cron, systemd, or Task Scheduler** entry. It registers nothing itself. |

## Make it yours

Write your own **receipt templates**, **morning summaries**, and **evidence instructions**, with the headings, wording, and layout you want. Add, replace, or remove **checks**. Create **shifts**, **evidence entries**, and **edge-case packs** for the way you work. The shipped templates are starting points you can change.

Open `/nightshift:customize` to see **every setting, template, and catalog entry** on one screen, or edit the files directly. Keep a workflow with one project or put it in your **personal catalog** to use across repositories. An entry with the same name as a shipped one replaces it. [Settings and catalogs](docs/knobs.md#catalogs) · [Create your own catalog entry](docs/add-to-a-catalog.md#only-for-you)

## Contributing

- **Share a workflow that works for you.** Turn a recurring task into a shift others can use, whether it works on a Git repository or a folder of research, documents, or other deliverables. Share the idea or contribute the Markdown entry. [Shift ideas and contributions · #21](https://github.com/orwa-mahmoud/nightshift/issues/21)
- **Share how you judge the work.** A screenshot, benchmark, recording, or another artifact can help someone review a change. Contribute your way of capturing it as an evidence entry. [Evidence ideas and contributions · #219](https://github.com/orwa-mahmoud/nightshift/issues/219)
- **Share your checks and edge cases.** Bring the commands that catch problems in your stack, or the cases you always test before shipping. Add a gate stack or an edge-case pack. [Checks and edge cases · #220](https://github.com/orwa-mahmoud/nightshift/issues/220)
- **Share what your shift delivered.** Link the requested work, the result, and what you found in review. Successful nights, interrupted shifts, and things you had to fix all help. [Shift receipts · #22](https://github.com/orwa-mahmoud/nightshift/issues/22)
- **Build an improvement to Nightshift.** Have an idea that makes Nightshift more useful? Build it and open a pull request, or propose the enhancement for discussion. [Contribute a change](CONTRIBUTING.md) · [Propose an enhancement](https://github.com/orwa-mahmoud/nightshift/issues/new?template=feature_request.yml)

[Contribution guide](CONTRIBUTING.md) · [Where to contribute code](docs/contribution-map.md)

If Nightshift is useful to you, [star the repository](https://github.com/orwa-mahmoud/nightshift) to help other developers discover it.

## Documentation

[Documentation index](docs/README.md#documentation) · [Website](https://nightshift.orwamahmoud.com/) · [FAQ](https://nightshift.orwamahmoud.com/faq) · [Command reference](docs/commands.md) · [Troubleshooting](docs/troubleshooting.md) · [Migrate an existing project](docs/migrate.md) · [Remote SSH and devcontainers](docs/remote-environments.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE) © [Orwa Mahmoud](https://orwamahmoud.com)
