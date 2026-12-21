# Recommended — a title, what to build, how it is checked and how it is committed

## When to use

Every item of a plan or a punch list. The nightshift skill's `references/plan/item-shape.md` gives
the rules each line follows.

## Parts

- **Title** — the item's checkbox line: its number and what it delivers, in bold.
- **What to build** — one or more sub-bullets saying plainly what the person wants and what done
  looks like.
- **Verify** — the commands that must pass before the item is ticked.
- **Evidence** — optional: what shows the work to a reviewer at a glance.
- **Budget** — optional: a soft and a hard limit, in time, tokens or both.
- **Commit** — the conventional commit subject in repository mode; in artifact mode the item leaves
  a receipt instead.

## Example

```text
- [ ] **1. Keep the chosen theme across reloads.**
  - Settings saves the theme as soon as it changes; reopening the page shows the theme last chosen.
  - Verify: `npm test settings`
  - Commit: `fix: keep the chosen theme across reloads`
```
