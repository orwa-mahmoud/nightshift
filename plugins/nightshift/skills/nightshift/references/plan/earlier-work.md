# What earlier work decided, tried and rejected

Read this before you propose the first approach for a question, and again when the discussion opens a new one.
The project's records may hold the answer, or the reason an obvious answer failed.

## The project's decision records come first

A project may keep decision records in its own repository: a decision log in `docs/decisions/`, or records of
another format, such as `docs/adr/`. Its whole team and every agent go by them, so they come before
Nightshift's own history. With none in the project, say nothing about it and go on with "Find it".

**Look them up** from the top of the repository, for the files the question is about, and the ones for everything:

```bash
python3 scripts/decisions.py affects <path> [<path> ...]
python3 scripts/decisions.py index global
```

Open only the records these list that touch the question; `<id>` is the file `docs/decisions/<id>.md`. While the
files are not known, `index <module>` lists a module's records. In a feature log read **Current state**, and the
**Changelog** only when the question changes or reverses something. When the script cannot run, search
`docs/decisions/` for the file's path, its folder and each folder above it: they stand below `affects:`. Records of
another format have no script: search them for the same paths and for the question's words, and read them as they
are.

**Say for each record**, in one line with its id, whether the change agrees with it, extends it or contradicts it.

- **It agrees or extends:** the line is enough. Go on, and ask nothing about it.
- **It contradicts an `accepted` record:** put that to the owner before you propose an approach or plan anything on
  it: what the record decided, its reason in its own words, and what the request would undo. Ask whether the
  decision changes or the request does. In a format with no such status, a record in force counts as accepted.
- **The record is `proposed`**, or a line of a feature log says "not approved yet": look for the question that names
  its id in the decision files, `$NS/shifts/*/inbox/decisions/`, `$NS/inbox/decisions/` and those of the filed shifts.
  With no answer there it binds nothing: say that it still waits for its owner. An approved one is in force, and only
  its status is late: give the plan's first item the line `Decision record: set <id> to accepted, approved by <name>,
  and <old id> to superseded`. A shift brings it up to date before its first item in any case, as
  `$NIGHTSHIFT_PLUGIN_ROOT/skills/nightshift/references/shift/decision-records.md` says.

**The item says which record it writes.** The room writes only the plan, so the shift writes the record, with the
code. An item that makes or changes a decision worth a record carries one line for it. The project's own
`docs/decisions/README.md` says what is worth one and of which kind; a bug fix, a refactor or a trivial choice gets no
line.

```text
- Decision record: new ADR in `auth/`, "Sign in with passkeys", replaces `auth/2026-12-10-passwordless-login`; approved by <the owner's name>
- Decision record: one line in the feature log `auth/otp-login`: codes expire after 3 minutes; approved by <the owner's name>
```

**With nobody to ask**, in a plan you write alone or a shift Hunt composes, look them up all the same. A choice of
your own follows the accepted records. When what the owner asked for goes against one, keep the item and write
that into it, with no "approved by":

```text
- Decision record: goes against `auth/2026-12-10-passwordless-login` (password resets were the largest support category); the owner has not been asked
```

## Find it

Then look through what Nightshift keeps of its own shifts and plans.

Take the few words that name the question: the feature, the part of the code, the library, and what the owner
calls it. Search for them, ignoring case, and read only what the search finds. Never read the archive whole.

Look in this order, and stop when the question is covered:

1. **The condensed history**, when the project has one: the `## Condensed history` section of
   `history-index.md` at the top of the archive (`ns path archive` prints the folder). Each subject there gives
   what holds now, why, and what it replaced. Open a subject's `Detail:` file, `history/<subject>.md`, only
   when the subject touches the question; it holds the rejected options with their reasons.
2. **The decisions**: `$NS/decisions.md` lists every decision of the project with its shift and its state. Open the
   ones whose title touches the question. An answer the owner wrote counts for more than the default beside it.
3. **The shifts**, live and filed: `shifts/*/` and the shift folders of the archive, also one level deeper. In each, search
   - `receipts/*.md`, under "Tried and rejected" and "Not verified";
   - `discussion.md` and `decisions/*.md`, the lines `Decided:` and `Rejected:`;
   - `inbox/snag-log.md` and `inbox/decisions/`;
   - `items/*.md` and `contract.md`, or the one `punch-list.md` of an older record.
4. **The other plans** under `plans/`, their `discussion.md` and `decisions/`, for the same question still open.

A subject that says its records were removed, in its `Removed:` line, is all there is: use it as it stands.

## Say what you found

Before the options, tell the owner in a line or two what the records hold: what was decided or tried, in which
shift and when, and the reason, with the file. When they hold nothing on the question, one line says so.

Then use it:

- **A decision in force** stands. Build the options on it, or say plainly that you propose to change it and why.
- **A rejected approach** is not proposed as if it were new. Name the attempt and its reason first. Propose it again
  only when you can say what has changed: the reason no longer holds, was weak, or depended on something that is
  gone. The record's own mark helps, open, conditional or closed; with no mark, judge the reason.
- **Something not verified** is a question to settle in this plan, never a fact.
- **Records that disagree**: the newer one holds, unless the owner says otherwise. Show both.

A record is evidence, not permission: what the owner allowed for one shift is not allowed for this plan. When the
code no longer matches what a record says, the code is what is true now; say that too.

Write what counted into the plan's discussion, as `Decided:` or `Rejected:` with a link to the record, so the next
plan finds it in one step.
