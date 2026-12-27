# One shift across several repositories

A folder that holds several independent Git repositories, and is not a repository itself, can be worked as
one workspace: one plan, one shift and one set of receipts, with a branch and a worktree in each repository
the work touches.

```text
shop/                  ← the workspace you open, with .nightshift/
├── api/               ← a repository
├── web/               ← a repository
├── notes/             ← your own folder, left alone
└── .nightshift/
```

## Choose the repositories

Setup finds them and asks which ones your shifts work on. Everything you leave out stays outside every shift.
From a terminal:

```bash
ns work-target --mode workspace --repository api --repository web
```

Run it again to change the choice. A folder recorded earlier as a plain folder keeps that mode until you
choose; Doctor says when it holds several repositories. To work in one of them alone, record that one:
`ns work-target --path api`.

## Say where an item works

```text
# 2. Show the new field.

- [ ] Done <!-- id: bb22 -->

- Repositories: web
```

An item without the line works in every chosen repository. A name that is not one of them is refused before
the shift starts.

## Branches and worktrees

Start makes the shift's branch, under one name, in each repository its open items work in. With `--branch`,
a new branch starts from that repository's own remote default branch, as last fetched. A repository where
that is missing or unclear is named before anything moves. Without `--branch`, the branch starts from the
commit your checkout stands on.

```text
.nightshift/worktrees/
├── <shift>/api              the shift's worktree in each repository
├── <shift>/web
└── <shift>-builder-bb22/web   a Builder's, only where its item works
```

`shift.worktreeRoot` moves that folder. A Reviewer and a Judge get no worktree: they read the Builder's, in
every repository, and a verdict or a ballot names the commit it read in each.

## Checks and merges

In the `## Gates` block, a line that opens with a repository's name holds that repository's own checks, in
backticks. Any other line is shared:

```text
- api: `cargo test`
- web: `npm test`
- `make contract`
```

`ns integrate --item <id>` merges the Builder's work one repository at a time, then lists the checks this
item's changes call for and the folder to run each in. A conflict in one repository stays there to be
settled while the others are merged. Run the command again for what is left; work already merged is left as
it is. An item is ticked only when every repository is merged and checked. `ns status` shows where each
Builder's work stands, and the receipt lists the commits by repository.

Nothing is pushed, and each repository is merged into your own checkout by you: the morning receipt gives the
commands.

## Ports, databases and caches

When Builders work side by side, each may need its own port or database. `shift.prepare` runs in the shift's
worktrees, `shift.prepareBuilder` in each Builder's, and both are told which one they serve:
`NIGHTSHIFT_BUILDER_INDEX` is `0` for the Coordinator and a different number for each Builder.
`shift.teardown` takes away what they made. [Shift, handoff and archive](knobs.md#shift-handoff-and-archive)
has the settings.

---

[Agents and competitions](agents.md#agents-and-competitions) · [A shift from plan to archive](shift-lifecycle.md#a-shift-from-plan-to-archive) · [Documentation index](README.md#documentation)
