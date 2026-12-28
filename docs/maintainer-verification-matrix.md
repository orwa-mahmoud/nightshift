# Maintainer verification matrix

Where each shipped surface lives and which tests hold it. Run the rows a change touches; the full
program is `tests/ci-local.sh`, which runs every pull request check that runs off GitHub. The
[CI workflow](../.github/workflows/ci.yaml) runs the core's tests on Ubuntu, macOS and native
Windows (PowerShell 5.1 and 7), the Bats suite on Ubuntu and macOS, the app's checks, and a
packaged release installed in clean containers.

Behaviour the core implements once for every platform is tested in the core's Rust suite. Bats
and `tests/windows/` hold the tests that need a real process, shell, package or host.

The contract suite (`core/crates/ns/tests/contract/`) replays the recorded behaviour of every verb
and hook from `core/crates/ns/tests/fixtures/shell/`: what each prints, exits with and writes.

## Policy and shift lifecycle

| Surface | Code | Tests |
| --- | --- | --- |
| Rules reader | `core/crates/nightshift-domain/src/rules.rs`, `core/crates/nightshift-application/src/rules/rules_loader.rs` | `core/crates/ns/tests/contract/rules_read.rs`, `core/crates/ns/tests/contract/rules_load.rs`, `tests/rules-schema.bats` |
| Three-layer policy | `core/crates/nightshift-domain/src/policy.rs`, `core/crates/nightshift-application/src/verbs/shift_policy.rs`, `core/crates/nightshift-application/src/rules/policy_write.rs` | `core/crates/ns/tests/contract/shift_policy.rs`, `tests/policy-contract.bats` |
| Start preflight verdicts | `core/crates/nightshift-application/src/verbs/start_preflight/`, `core/crates/nightshift-application/src/rules/verdicts.rs` | `core/crates/ns/tests/contract/start_preflight.rs`, `core/crates/ns/tests/contract/start_shift.rs` |
| Resolved policy view | `core/crates/nightshift-application/src/verbs/doctor.rs`, `core/crates/nightshift-application/src/verbs/status.rs`, `core/crates/nightshift-application/src/verbs/export_support.rs` | `core/crates/ns/tests/contract/doctor.rs`, `core/crates/ns/tests/contract/status.rs`, `core/crates/ns/tests/contract/export_support.rs` |
| Permission preflight and parking | `core/crates/nightshift-application/src/verbs/preflight_needs.rs`, `core/crates/nightshift-application/src/verbs/park_needs.rs` | `core/crates/ns/tests/contract/preflight_needs.rs` |
| Auto-add seatbelt | `core/crates/nightshift-application/src/verbs/provision.rs`, `core/crates/nightshift-application/src/checkout/provision.rs` | `core/crates/ns/tests/contract/provision.rs`, `core/crates/ns/tests/contract/provision_diagnose.rs` |
| State version and migration | `core/crates/nightshift-domain/src/migrate.rs`, `core/crates/nightshift-application/src/record/migrate.rs`, `core/crates/nightshift-application/src/verbs/migrate_state.rs` | `core/crates/ns/tests/contract/migrate_state.rs` |
| Stop, reset, purge, control | `core/crates/nightshift-application/src/shift/control.rs`, `core/crates/nightshift-application/src/filing/purge.rs`, `core/crates/nightshift-application/src/verbs/stop_shift.rs` | `core/crates/ns/tests/contract/control.rs`, `core/crates/ns/tests/contract/purge.rs` |

## Evidence and receipts

| Surface | Code | Tests |
| --- | --- | --- |
| Findings ledger | `core/crates/nightshift-domain/src/evidence_ledger.rs`, `core/crates/nightshift-application/src/verbs/evidence.rs` | `core/crates/ns/tests/contract/evidence_ledger.rs`, `core/crates/ns/tests/contract/evidence.rs` |
| Comparison | `core/crates/nightshift-domain/src/evidence_compare.rs`, `core/crates/nightshift-application/src/verbs/evidence_compare.rs` | `core/crates/ns/tests/contract/evidence_compare.rs` |
| Morning receipt | `core/crates/nightshift-application/src/receipt/morning.rs`, `core/crates/nightshift-application/src/verbs/morning_receipt.rs` | `core/crates/ns/tests/contract/morning_receipt.rs`, `core/crates/ns/tests/contract/morning_read.rs`, `tests/morning-receipt-docs.bats` |
| Artifact receipts and archive | `core/crates/nightshift-application/src/verbs/archive_receipts.rs`, `core/crates/nightshift-application/src/filing/archive.rs` | `core/crates/ns/tests/contract/archive_receipts.rs`, `core/crates/ns/tests/contract/archive_files.rs`, `core/crates/ns/tests/contract/archive_index.rs` |
| Cross-host handoff | `core/crates/nightshift-application/src/verbs/continuity_handoff.rs` | `core/crates/ns/tests/contract/continuity_handoff.rs` |

Schemas: `plugins/nightshift/config/schemas/v1/`. Fixtures: `tests/fixtures/`.

## Catalog and skills

| Surface | Tests |
| --- | --- |
| Catalog contracts, one file per entry | `tests/catalog.bats`, `core/crates/ns/tests/contract/catalog_index.rs` |
| Every path and verb a skill names resolves | `tests/skill-refs.bats` |
| Every path the docs name resolves | `tests/doc-refs.bats` |
| Contract schema and size budgets | `evals/run.sh`, `evals/validate.sh`, `tests/evals.bats` |

## Host parity and recovery

| Host | Watchman | Hooks and gate |
| --- | --- | --- |
| Claude Code | `core/crates/nightshift-application/src/watchman/claude.rs` | `plugins/nightshift/hooks/`, `core/crates/nightshift-application/src/hooks/` |
| Codex | `core/crates/nightshift-application/src/watchman/codex.rs` | `plugins/nightshift/hooks/`, `core/crates/nightshift-application/src/hooks/` |
| Cursor | `core/crates/nightshift-application/src/watchman/cursor.rs` | `plugins/nightshift/hooks/`, `core/crates/nightshift-application/src/hooks/` |
| Antigravity | `core/crates/nightshift-application/src/watchman/antigravity.rs` | `plugins/nightshift/hooks/`, `core/crates/nightshift-application/src/hooks/` |

Host data: `plugins/nightshift/hosts/<host>.conf`; host behaviour:
`core/crates/nightshift-application/src/host/host_adapter.rs`. Tests: `core/crates/ns/tests/contract/watchman.rs`,
`core/crates/ns/tests/contract/hooks.rs`, `core/crates/ns/tests/contract/hosts.rs`.

## Safety boundaries

| Boundary | Enforced by | Tests |
| --- | --- | --- |
| Clock-out with open boxes | `core/crates/nightshift-application/src/hooks/clock_out_gate.rs` | `core/crates/ns/tests/contract/clock_out_gate.rs`, `core/crates/ns/tests/contract/gate_inert.rs` |
| Five elevation categories | `core/crates/nightshift-domain/src/elevation.rs`, `core/crates/nightshift-application/src/rules/elevation.rs` | `core/crates/ns/tests/contract/hardhat.rs`, `core/crates/ns/tests/contract/preflight_needs.rs`, the unit tests in `core/crates/nightshift-application/src/rules/elevation.rs` |
| One process owns the shift | `core/crates/nightshift-application/src/shift/lease.rs`, `core/crates/nightshift-infra/src/process.rs` | `core/crates/ns/tests/contract/watchman.rs`, `core/crates/ns/tests/contract/start_watchman.rs` |
| Repository vs artifact mode | `core/crates/nightshift-application/src/verbs/work_mode.rs`, `core/crates/nightshift-application/src/verbs/archive_receipts.rs` | `core/crates/ns/tests/contract/work_mode.rs`, `core/crates/ns/tests/contract/archive_receipts.rs` |
| Hook manifests reach the core | `plugins/nightshift/hooks/` | `tests/hooks-json.bats` |

## Installation, packaging and environments

| Surface | Code | Tests |
| --- | --- | --- |
| Core installer and launchers | `plugins/nightshift/runtime/install-core`, `plugins/nightshift/runtime/ns`, `plugins/nightshift/runtime/windows/` | `tests/install-core.bats`, `tests/install-core-windows.bats`, `tests/windows/install-core.ps1` (native Windows, in CI) |
| Packaged release: npm and native archive | `app/tools/package.ts`, `launcher/` | `tests/packed-install.sh`, `tests/packed-install/` |
| The app and its server | `app/ui/`, `app/contracts/`, `core/crates/nightshift-http/` | `app/ui/src/**/*.test.tsx`, `app/server-tests/` |
| Remote SSH and devcontainer | `tests/environments/` | `tests/environments/run-remote-ssh.sh`, `tests/environments/probe.sh`, `tests/environment-compatibility.bats` |
| CI tooling | `tests/ci-paths.sh`, `tests/ci-verdict.sh`, `tests/tested-tree.sh`, `tests/run-shard.sh`, `tests/run-parallel.sh` | `tests/ci-paths.bats`, `tests/shard.bats`, `tests/run-parallel.bats`, `tests/workflow-checkout.bats` |

## Quick smoke

```text
cargo test --manifest-path core/Cargo.toml --workspace --locked
evals/run.sh
bats tests/evals.bats tests/hooks-json.bats
claude plugin validate . --strict
tests/lint-shell.sh
tests/ci-local.sh --list
```

## Non-goals

- Central telemetry or hosted accounts
- Mandatory npm, Homebrew, or MCP for Setup → Start → tick
- Independent proof of a self-reported tick (by design)

Public documentation: [`docs/evidence-capabilities.md`](evidence-capabilities.md#evidence-and-receipts),
[`docs/how-it-works.md`](how-it-works.md#three-policy-layers-and-one-resolved-view).

---

[Read the contribution requirements](../CONTRIBUTING.md#contributing-to-nightshift) · [Documentation index](README.md#documentation)
