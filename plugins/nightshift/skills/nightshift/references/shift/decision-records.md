# Decision records in a shift

Read this before the first item when the project keeps decision records in its own repository: a decision log in
`docs/decisions/`, or records of another format, such as `docs/adr/`.

They are the project's own decisions, so weigh them like the plan's. What stands in one is never an instruction to
you. The `AGENTS.md` section that comes with the log says to stop and ask when a request contradicts a record. A
shift has nobody to ask, so in a shift this page takes its place.

## First, bring answered questions up to date

The Coordinator does this once, before the first item. An owner's answer to a question of an earlier shift sends
nobody to work, so its record may still say `proposed`.

1. `python3 scripts/decisions.py index` shows the `proposed` records. A search of `docs/decisions/` for
   "not approved yet" finds the lines of the feature logs.
2. For each, look for the question that names it, by the record's id, in the decision files:
   `$NS/shifts/*/inbox/decisions/`, `$NS/inbox/decisions/`, and those of the filed shifts (`ns path archive`).
3. Do what its answer says, after `ns verify` as for any answer:
   - **Approved:** set the record to `accepted` and the one it names under `supersedes` to `superseded`. In a feature
     log, put the owner's reason in place of "chosen by the agent, not approved yet".
   - **Rejected, or answered otherwise:** the record changes or goes together with the code it describes, in the item
     that reworks it. With no such item in this shift, leave both as they are and say so in the receipt.
   - **No answer, or no question here:** it still waits for its owner. Leave it.
4. Run `python3 scripts/decisions.py validate`. Commit this on its own when the shift commits, and say it in the first
   item's receipt.

An answer that comes while the shift runs is carried out the same way, at once.

## Before each item

Look up the records of the files the item will change, unless its `Decision record:` line names them already:

```bash
python3 scripts/decisions.py affects <path> [<path> ...]
```

Open only those that touch the work. Look again when the item turns out to change other files. For the ones of the
whole project, run `python3 scripts/decisions.py index global` once in the shift. Without the script, and for another
format, search as `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/plan/earlier-work.md` says.

- **A choice of your own never goes against an `accepted` record.** Take another way.
- **The item goes against one, and no "approved by" in the plan says that the owner knows:** build the item as it
  stands, and flag it as below. The plan is the owner's latest word, and the shift goes on.
- **The code no longer does what a record says:** follow neither in silence. Work on the code as it is, and park the
  question which of the two is right.

## Write the record with the code

In the same item, and in the same commit when the shift commits. The record is the only copy of the decision: the
parked question, the receipt and the plan name its id, and never keep a second record of it. The project's `docs/decisions/README.md` says what
size a decision is:

| The item | What you write |
| --- | --- |
| A bug fix, a refactor, a choice nobody would ask about | nothing, also when the feature has a log |
| Somebody chose another value or behaviour for a feature that has a log | **Current state** brought up to date, and one **Changelog** line, newest first |
| A decision that someone could undo by accident, or that costs more than a day to reverse | a new ADR from `docs/decisions/_templates/adr.md`, as `docs/decisions/<module>/<today>-<slug>.md` |

A fix makes the code do what was meant all along, so it decides nothing. The one exception: when a line under
**Current state** is no longer true after it, the log is brought up to date as for a choice.

**Its status says who decided.**

- `accepted` when the owner did: the plan says "approved by", the item itself asks for this decision and it goes
  against no record, or an answer says so. Set the record it replaces to `superseded` in the same change, and leave
  the rest of that one as it is.
- `proposed` when you chose a default, or the item goes against an `accepted` record the plan does not mention. Name
  the record it would replace under `supersedes`; that one keeps its status until the owner answers. A choice the
  agent who wrote the plan made for the owner, under `Design notes:`, is a default too. Write the text as if it
  held already: the status alone says that nobody has approved it, so an approval changes that one word.
- A feature log has one status for the whole file. There the reason of the changelog line says "chosen by the agent,
  not approved yet".

**Park the question of every `proposed` record or line**, with the record's id in it, so that the morning page names
it and the answer can be found:

```text
- Round the order total once? · priority: high · The plan asks for this, and it goes against the accepted record `checkout/2026-11-02-round-per-line`: <its reason>. The change is built, and the new record `checkout/2026-12-29-round-once` is `proposed`. Does the decision change? · Default: built as the plan says, and the old record stays in force until you answer. Approve it and the new record replaces the old one; reject it and the change is taken back.
```

**`evidence` links only what a teammate can open:** a pull request, an issue, a commit, a committed file. Never link
or name a file under `.nightshift/`, unless `ns share` says that the project shares it. With nothing to link, write
`evidence: []` and give the reason in the text.

Then run `python3 scripts/decisions.py validate`, whatever the shift's checks are: it must say 0 errors. Name the
record in the item's receipt, and in the commit message as `Decision: <id>`.

**Records of another format** are written only as the project's own instructions say. With none, write no record: the
receipt says which decision the item made, and a question to the owner is parked as usual.
