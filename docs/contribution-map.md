# Choose your contribution

Nightshift accepts documentation, tests, core, recovery, platform, and shift-catalog work. Start
with the row that matches what you already know, then read
[`CONTRIBUTING.md`](../CONTRIBUTING.md#contributing-to-nightshift) before changing files.

If no linked issue fits, open an issue before doing anything beyond a typo or small fix. The
[good first issue list](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
is the shortest current queue.

## Pick a path

| Area | A good first contribution | Know before starting | Likely files | Minimum verification | Current work |
| --- | --- | --- | --- | --- | --- |
| **Shift catalog** | Add one narrow, reusable night shift, evidence entry, gate stack or edge-case pack ([Add to a catalog](add-to-a-catalog.md#add-to-a-catalog)) | Markdown, a concrete definition of done, and the failure modes the shift must refuse | `plugins/nightshift/skills/nightshift/references/compose/shifts/` | `bats tests/catalog.bats` and `cargo test --manifest-path core/Cargo.toml --locked --test contract catalog`; for priority contracts also `evals/validate.sh` and `tests/evals.bats` (schema and size budgets) | [Propose a shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=catalog_shift.yml) or join [#21](https://github.com/orwa-mahmoud/nightshift/issues/21) |
| **Documentation** | Shorten a path to a first successful shift or document a verified layout | The behavior being documented; reproduce every command you change | `README.md`, `docs/`, `examples/`, skill `SKILL.md` files | Run the focused contract test when one exists: `bats tests/doc-refs.bats tests/skill-refs.bats tests/bad-night-template.bats tests/github-templates.bats`; then `claude plugin validate . --strict` | [Open documentation work](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+docs%22) |
| **Testing** | Add a regression for one observed failure | Rust tests and the contract fixtures, or Bats for a documentation, skill or manifest contract | `core/crates/*/tests/`, `core/crates/ns/tests/contract/`, `tests/*.bats`, `tests/fixtures/` | Run the changed test directly, then `cargo test --manifest-path core/Cargo.toml --locked` | Check [open testing work](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+testing%22); if the queue is empty, propose one reproducible gap first |
| **Runtime** | Fix a diagnosed setup, state, scheduling, import, or support-bundle problem | Rust, filesystem safety, and the verb's recorded contract | `core/crates/nightshift-domain/`, `core/crates/nightshift-infra/`, `core/crates/nightshift-application/src/verbs/`, the matching `core/crates/ns/tests/contract/` file | Run the matching contract test, then `cargo test --manifest-path core/Cargo.toml --locked` and `cargo clippy --manifest-path core/Cargo.toml --workspace --all-targets --locked -- -D warnings` | [Open runtime work](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+runtime%22) |
| **Recovery** | Add evidence for an observed recovery failure or fix a proven classification bug | Process evidence, session identity, process leases, transcripts, and conservative stand-down behavior | `core/crates/nightshift-application/src/watchman/`, `core/crates/nightshift-application/src/shift/lease.rs`, `core/crates/nightshift-application/src/shift/revival.rs`, `core/crates/ns/tests/contract/watchman.rs` | `cargo test --manifest-path core/Cargo.toml --locked --test contract watchman`, then `cargo test --manifest-path core/Cargo.toml --locked` | [Open recovery work](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22area%3A+recovery%22) |
| **Hooks and guards** | Fix a reproducible gate or deny-rule defect | Host hook payloads, fail-closed behavior, and the distinction between mechanical enforcement and the working convention | `core/crates/nightshift-application/src/hooks/`, `core/crates/nightshift-application/src/host/hardhat.rs`, `plugins/nightshift/hooks/`, `core/crates/ns/tests/contract/clock_out_gate.rs`, `core/crates/ns/tests/contract/hardhat.rs` | `cargo test --manifest-path core/Cargo.toml --locked --test contract clock_out_gate`, `cargo test --manifest-path core/Cargo.toml --locked --test contract hardhat`, `bats tests/hooks-json.bats`, then `cargo test --manifest-path core/Cargo.toml --locked` | Check [open bugs](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3Abug); if the queue is empty, open an issue with blocked-stop and permitted-stop evidence |
| **Platform support** | Extend the verified matrix, or reproduce an unsupported boundary before designing a fix | The target OS/container, scheduling, paths, process evidence, and filesystem semantics | `core/crates/nightshift-infra/src/process.rs`, `plugins/nightshift/runtime/`, `tests/environments/`, [Native Windows](windows.md#native-windows), [Remote environments](remote-environments.md#remote-ssh-and-devcontainers) | Run `cargo test --manifest-path core/Cargo.toml --locked` on the platform and the environment probe, then preserve the exact supported and refused boundary in docs; also run the Bats suite, shellcheck, and strict plugin validation | Open [Linux](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22platform%3A+linux%22), [Windows](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22platform%3A+windows%22), and [container](https://github.com/orwa-mahmoud/nightshift/issues?q=is%3Aissue+is%3Aopen+label%3A%22platform%3A+containers%22) work |
| **Shift receipts** | Report one documented public-repository shift, including what failed | A shift you can disclose and permanent links to its commits or PR | [`examples/bad-night-template.md`](../examples/bad-night-template.md#bad-night-receipt-template) or an issue comment | `bats tests/bad-night-template.bats`, check every link, and remove private identifiers | [#22](https://github.com/orwa-mahmoud/nightshift/issues/22) |

## The easiest code-free path

A catalog entry is one new Markdown file and changes nothing shared. Shifts, evidence entries, gate
stacks and edge-case packs all work the same way:
[Add to a catalog](add-to-a-catalog.md#add-to-a-catalog) has the table of catalogs, the three
steps, and what makes a good entry.

The rules specific to each catalog are in the
[shift recipe](../plugins/nightshift/skills/nightshift/references/compose/catalog-recipe.md#adding-a-shift-to-the-catalog)
(the required ending, discovery method, definition of done, refusals, verification, and supported
stacks) and the
[evidence recipe](../plugins/nightshift/skills/nightshift/references/evidence/recipe.md#adding-an-evidence-catalog-entry).

## Before opening a pull request

1. Confirm the issue or proposal agrees with the change.
2. Run the focused checks from the map.
3. Run the repository-wide checks required by
   [`CONTRIBUTING.md`](../CONTRIBUTING.md#checks) when the change can affect shared behavior.
4. Keep the pull request to one concern and report the exact commands and results.
5. Do not edit release manifests or `CHANGELOG.md`; Release Please owns them.

---

[Read the contribution requirements](../CONTRIBUTING.md#contributing-to-nightshift) · [Documentation index](README.md#documentation)
