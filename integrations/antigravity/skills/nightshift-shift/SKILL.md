---
name: nightshift-shift
description: Draft, work, or review a Nightshift item in a local Git repository.
license: MIT
---

Use the Nightshift dispatcher at `runtime/ns` in the installed plugin directory. Resolve it
relative to this skill's file, two directories up. If the path cannot be resolved, use
`agy plugin list --json` to find the installation. Use the absolute dispatcher path from the
host-opened repository for every command below.

For a managed CLI run identified by the Nightshift PreInvocation hook, use the run and approved
punch list named by the hook. The launcher has already armed that run. Work the existing list
without adding items or changing the contract. Apply steps 3 and 4 to each item. If blocked or
waiting for permission, write what happened in the receipt and end the turn.

For an attended run:

1. Run `git rev-parse --show-toplevel` and work from that repository root. Ask which repository
   to use if the workspace has several. If Nightshift already exists, run `ns status` first.
   If several runs are present, ask for the run name and set `NIGHTSHIFT_RUN` on each dispatcher
   command. Resolve the arming and stop markers with `ns path armed stop`. Leave an armed run
   to its current host. If the run has a stop order, ask the owner which run to use. If Status
   points at a different work target, ask the owner to open it.
2. For a new plan, show the owner one bounded item with a verification command or expected
   result. Wait for approval before changing repository files. After approval, run
   `ns scaffold` if needed. Resolve the punch list with `ns path punch-list`. Preserve any
   existing contract and items. Add the approved item under `## Items` with its `Verify:` line.
3. When the owner asks to work an approved item, read the selected run's punch list and check
   the repository status. Work one item, preserve unrelated edits, and run the item's agreed
   verification. If a check fails or cannot run, leave the item open and record the result.
   If the owner or the contract asks for a commit, stage only the approved changes. Ask before
   publishing work.
4. Use `ns path receipts parking-lot` to locate the run's records. Create the receipts directory
   if it is missing. Write a Markdown file per item, with its label in the heading, the change,
   the verification command and outcome, and any open decision. Keep blocked decisions in
   the parking lot. Tick only the item whose approved work and checks are complete. End the turn
   so the owner can review the receipt before assigning more work.

When reviewing, read the receipt and inspect the changes. Report what the checks show, anything
that could not be verified, and the open items. Keep the run attended throughout.
