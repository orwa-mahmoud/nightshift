# Decision records

One place for every product and architecture decision, whatever tool or
workflow produced it.

## Layout

```
docs/decisions/
  config.yml        paths that require a decision record in PRs
  _templates/       copy these
  global/           cross-cutting decisions
  <module>/         one folder per module (auth, billing, ...)
```

There is no hand-edited index. Run the script instead; it is always current
and never causes merge conflicts. It needs Python 3.9 or later and nothing else:

```
python3 scripts/decisions.py index            # every module
python3 scripts/decisions.py index auth       # one module
python3 scripts/decisions.py affects src/auth/login.py
python3 scripts/decisions.py validate
```

## Two kinds of record

| Kind | Use for | File name |
|---|---|---|
| Feature log | A feature whose details get tuned over time | `<module>/<feature>.md` |
| ADR | A one-off significant decision | `<module>/YYYY-MM-DD-<slug>.md` |

Date-based ADR names mean two developers never collide on a number.

## What deserves a record

| Size | Test | Where it goes |
|---|---|---|
| Trivial | Nobody would ever ask why | Commit message |
| Small | A parameter or behaviour of an existing feature | One changelog line in the feature log |
| Significant | A new developer could undo it by accident, or reversing it costs more than a day | ADR |

## Changing a decision

- Tuning a feature: rewrite **Current state**, append one **Changelog** line
  with the reason and evidence. Do not create a new file.
- Reversing the core of a decision: new ADR with `supersedes: <old id>`, and
  change the old record's `status` to `superseded` once the new one is
  `accepted`.
- When a changelog passes about 20 lines, compress the oldest entries into one
  summary line. Git keeps the full history.

## Frontmatter

| Field | Required | Meaning |
|---|---|---|
| `type` | yes | `adr` or `feature-log` |
| `title` | yes | One line |
| `status` | yes | `proposed`, `accepted`, `superseded` |
| `date` | yes | Date decided (ADR) or last changed (feature log) |
| `affects` | yes | Repo paths this governs; used for lookup |
| `owner` | no | Person to ask |
| `supersedes` | no | Record id, e.g. `auth/2026-11-02-password-login` |
| `relates_to` | no | List of record ids |
| `evidence` | no | Links a teammate can open: spec, PR, ticket, meeting note |

A record's id is its path under `docs/decisions/` without `.md`.

`accepted` records are binding. A `proposed` one is a decision nobody has
approved yet: `affects` lists it so that it is seen, and it replaces nothing
until it is accepted.

Keep each value on its own line, and put it in quotes when it holds `: ` or
` #`, or starts with a sign such as a backtick. `validate` names the file and
the line of anything it cannot read.

## Using a spec tool (Superpowers, Spec Kit, or none)

Keep the tool's output where it puts it. Link it under `evidence`. The record
here is the short distilled outcome; the spec is the long reasoning behind it.
