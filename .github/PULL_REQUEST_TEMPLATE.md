<!-- Thanks for contributing to Nightshift! -->

## What does this PR do?

<!-- A short summary of the change and the motivation. Link any related issue: "Closes #12". -->

## Checks

Tick the ones that apply to the files you changed; leave the rest.

- [ ] Ran the focused checks for this area from the
      [contribution map](https://github.com/orwa-mahmoud/nightshift/blob/main/docs/contribution-map.md).
- [ ] The core changed: `cargo fmt`, `cargo clippy -D warnings` and `cargo test` pass in `core/`.
- [ ] Shell changed: `shellcheck -x` passes, and it stays portable to macOS bash 3.2 with no
      GNU-only flags.
- [ ] The stop gate changed: the description shows one blocked stop and one permitted stop.
- [ ] Commands, hooks or the contract changed: the docs say so.
- [ ] **Shift catalog:** I ran the proposed shift at least once in Nightshift and personally
      evaluated whether it achieved its intended outcome.
- [ ] **Evidence kind:** I used the proposed evidence kind in at least one Nightshift shift and
      personally evaluated its usefulness for verification and review.
- [ ] **Gate stack:** I used the proposed gate stack in at least one Nightshift shift and personally
      verified that it accepts valid work and detects a relevant failure.
- [ ] **Edge-case pack:** I personally reviewed the proposed cases and evaluated their relevance
      and practical value for planning.
