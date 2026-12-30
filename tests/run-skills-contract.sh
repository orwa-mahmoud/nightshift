#!/usr/bin/env bash
# Plugin-prose CI: what a change to a skill, a reference or a catalog entry can break — catalog
# entries and their endings, references and commands that must resolve, frontmatter the hosts
# load, eval budgets, and the pages the skills point at. Templates the core copies, and any code,
# run the whole suite instead.
# The commands are checked against the built core: cargo build --manifest-path core/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/.."

# These files also run in the docs contract. When both lanes run, the docs lane owns them so
# they are not executed twice.
shared=true
if [ "${1:-}" = --skip-shared ]; then
  shared=false
fi

files=(
  tests/catalog.bats
  tests/evals.bats
  tests/morning-receipt-docs.bats
  tests/one-sentence-start.bats
  tests/seo-fixtures.bats
)
if [ "$shared" = true ]; then
  files+=(tests/doc-refs.bats tests/skill-refs.bats)
fi
cargo test --locked --manifest-path core/Cargo.toml -p nightshift-application --lib shipped_catalog_entries_pass_validation
bats "${files[@]}"
