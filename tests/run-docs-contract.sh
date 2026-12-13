#!/usr/bin/env bash
# Docs-only CI: what a change to README, docs/, examples/ or the GitHub templates can break —
# links and paths that must resolve, commands the docs name that the core must take, and issue
# forms GitHub must parse. Code changes run the whole suite, which includes these files.
# The commands are checked against the built core: cargo build --manifest-path core/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/.."

bats \
  tests/bad-night-template.bats \
  tests/doc-refs.bats \
  tests/environment-compatibility.bats \
  tests/github-templates.bats \
  tests/history-cleanup.bats \
  tests/skill-refs.bats
