# Add to a catalog

Nightshift's catalogs are trees of short Markdown files: folders group the entries, and an entry's
key is its path, such as `languages/php/laravel`. Adding an entry means writing one file. It needs
no code, and no other file changes: every listing finds a new file on its own.

| Catalog | One entry is | Shipped folder | Template | A good one to copy |
| --- | --- | --- | --- | --- |
| Shifts | a ready-made night of work | [`compose/shifts/`](../plugins/nightshift/skills/nightshift/references/compose/shifts/) | [`shift-entry.md`](../plugins/nightshift/skills/nightshift/references/templates/shift-entry.md) | [`environment-example-drift.md`](../plugins/nightshift/skills/nightshift/references/compose/shifts/operations/environment-example-drift.md) |
| Evidence | what a reviewer opens to judge one sort of change | [`evidence/kinds/`](../plugins/nightshift/skills/nightshift/references/evidence/kinds/) | [`evidence-kind.md`](../plugins/nightshift/skills/nightshift/references/templates/evidence-kind.md) | [`ui/general.md`](../plugins/nightshift/skills/nightshift/references/evidence/kinds/product/ui/general.md) |
| Gate stacks | the checks one kind of project runs | [`compose/gates/`](../plugins/nightshift/skills/nightshift/references/compose/gates/) | [`gates-stack.md`](../plugins/nightshift/skills/nightshift/references/templates/gates-stack.md) | [`python/general.md`](../plugins/nightshift/skills/nightshift/references/compose/gates/languages/python/general.md) |
| Edge-case packs | situations worth a test | [`plan/edge-cases/`](../plugins/nightshift/skills/nightshift/references/plan/edge-cases/) | [`edge-case-pack.md`](../plugins/nightshift/skills/nightshift/references/templates/edge-case-pack.md) | [`input.md`](../plugins/nightshift/skills/nightshift/references/plan/edge-cases/input.md) |
| Profiles | the sections a project or a plan takes from ready-made choices | [`profiles/`](../plugins/nightshift/skills/nightshift/references/profiles/) | [`profile.md`](../plugins/nightshift/skills/nightshift/references/templates/profile.md) | [`no-push.md`](../plugins/nightshift/skills/nightshift/references/profiles/no-push.md) |

## Three steps

1. **Copy the template** into the catalog's shipped folder, inside the group it belongs to where
   the catalog has one. Name the file for your entry in lowercase words joined by hyphens and
   ending in .md, such as nightly-docs.md. An entry with several concerns is a folder instead:
   general.md for the entry itself and one file per concern beside it. A new group is a folder
   with a `README.md` whose title names it.
2. **Write it your way.** The template is a starting point; its headings are not required.
   Include content beyond headings, comments and metadata. A shift needs an ending and a
   nonempty `Verify:` instruction in the item copied into the plan. Nightshift also checks a gate
   stack's `Match:` line, a label's optional color and an evidence kind's optional
   `evidence-check` block. To check an entry from the repository root, run
   `plugins/nightshift/runtime/ns catalog-index --catalog <catalog> --check-draft <your-file>`.
3. **Open a pull request** with that one file. Use `Refs` with the issue number for your
   [contribution type](../CONTRIBUTING.md#choose-a-contribution).

## Only for you

To use an entry without contributing it, keep it on your machine: ask Customize for a new entry,
and it copies the template into your user folder for every project, or into this project's
`.nightshift/catalogs/<catalog>/` for that one only.
`ns catalog new --catalog <catalog> --key <folder>/<name>` does the same from a terminal, with
`--for me` for your user folder, and the app does it too: a profile in Settings, any other entry
on the Catalogs page for all your projects, or under Catalogs in a project, which asks whether it is
for all your projects or only that one. Your entry wins over a shipped one at the same path.
[Owner knobs](knobs.md#catalogs) lists every place an entry can live, and how to use your own
template.

## What makes a good entry

- **Shifts:** whether it is finite or open-ended, how it finds the work, when it is done (stated
  as something a check can confirm), what it will never do, and the Verify line. The full rules
  are in the [shift recipe](../plugins/nightshift/skills/nightshift/references/compose/catalog-recipe.md#the-six-things-an-entry-must-declare).
- **Evidence entries:** a concrete file name, width, command or figure in every line. The
  optional `evidence-check` block only counts files. Rules: the
  [evidence recipe](../plugins/nightshift/skills/nightshift/references/evidence/recipe.md#adding-an-evidence-catalog-entry).
- **Gate stacks:** commands you have run on that kind of project, a Detect section naming the
  files that signal it, and one `Match:` line. Rules:
  [adding a stack](../plugins/nightshift/skills/nightshift/references/compose/gates-catalog.md#adding-a-stack).
- **Edge-case packs:** named, concrete cases, and at least one WHEN/THEN line someone could test.
  Rules: [adding a pack](../plugins/nightshift/skills/nightshift/references/plan/edge-cases.md#adding-a-pack).

Narrow beats broad. "Clear Ruff findings in a Django project" can say exactly when it is done;
"improve Python code" cannot.

---

[Choose a contribution](contribution-map.md#choose-your-contribution) · [Documentation index](README.md#documentation)
