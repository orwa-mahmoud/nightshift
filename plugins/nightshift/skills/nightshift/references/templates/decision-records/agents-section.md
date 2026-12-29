## Decision records

Product and architecture decisions live in `docs/decisions/`, one folder per
module plus `global/`. They are the source of truth for *why* the code is the
way it is. Tool-specific folders (for example `docs/superpowers/`) are working
drafts and evidence, not the record.

### Before planning any change

1. Find the records that govern the files you expect to touch:
   `python3 scripts/decisions.py affects <path> [<path> ...]`
   Without Python, search `docs/decisions/` for the file's path, its folder and
   each folder above it: `src/auth/login.py`, `src/auth/`, `src/`. The paths a
   record governs stand on the lines below its `affects:`.
2. If you do not know the paths yet, list the module's records:
   `python3 scripts/decisions.py index <module>`  (always include `global`)
3. Open only the records returned. For feature logs, read **Current state**
   first; read **Changelog** only if the request changes or reverses something.
4. In your plan, name each record the change touches and say whether the
   change is consistent with it, extends it, or contradicts it.
5. If the request contradicts an `accepted` record, stop and say so before
   writing code. Quote the changelog line and its reason.

### Trust rules

- Only `accepted` records are binding. A `proposed` one is a decision nobody
  has approved yet: name it, and do not build on it as if it were settled.
  Ignore `superseded` ones unless asked about history.
- If a record disagrees with the code, do not silently follow either one.
  Report the mismatch and ask which is right.

### After a spec or plan is approved, before writing code

Classify the decision (see `docs/decisions/README.md`):

- Trivial: commit message only.
- Small: update **Current state** and append one **Changelog** line in the
  feature log.
- Significant: new ADR from `docs/decisions/_templates/adr.md`, `accepted` when
  a person approved the decision and `proposed` when you chose it yourself.

Never rewrite an accepted ADR. Write a new one with `supersedes:`, and set the
old one's status to `superseded` once the new one is `accepted`.

### Commits and pull requests

- Name the record in the commit message: `Decision: auth/otp-login`
- Fill in the "Decision record" section of the pull request, where there is one.
- Run `python3 scripts/decisions.py validate` before pushing.
