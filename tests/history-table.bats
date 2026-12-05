#!/usr/bin/env bats
# The table of shifts at the top of the history index, on both runtimes.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
MODULE="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1"

history_site() { # <dir> — an archive with three entries, a condensed section and one filed index
  mkdir -p "$1/2026-03-01-b/receipts"
  printf '# Receipts — 2026-03-01\n\n| Item |\n' >"$1/2026-03-01-b/receipts/README.md"
  cat >"$1/history-index.md" <<'EOF'
# Archived shifts

One entry per filed folder.

## 66f01a82 — First shift (0.1.0)

objective: the long text
outcome: 3/3 ticked; left | right
duration: 2026-01-05T10:00:00Z → 2026-01-05T12:00:00Z

## 2026-03-01-b — Second, with "marks" (0.2.0)

outcome: 1/2 ticked
usage: 4h 12m working
ending: stopped

## 2026-03-01-b — Second, with "marks" (0.2.0)

ending: done

## Condensed history

Kept as it is.
EOF
}

@test "each entry is one row, newest first, and a second run changes nothing" {
  a="$BATS_TEST_TMPDIR/archive"
  history_site "$a"
  cp "$a/history-index.md" "$a/before"
  bash -c '. "$1"; ns_history_table "$2"' _ "$LIB" "$a"
  grep '^| 2' "$a/history-index.md" >"$a/rows"
  cat >"$a/want" <<'EOF'
| 2026-03-01 | [Second, with "marks" (0.2.0)](#2026-03-01-b--second-with-marks-020-1) | unavailable | unavailable | done |
| 2026-03-01 | [Second, with "marks" (0.2.0)](#2026-03-01-b--second-with-marks-020) | 4h 12m working | 1/2 ticked | stopped |
| 2026-01-05 | [First shift (0.1.0)](#66f01a82--first-shift-010) | unavailable | 3/3 ticked; left \| right | unavailable |
EOF
  diff -u "$a/want" "$a/rows"
  # Every line of the index is still there, in order.
  awk '/nightshift:history/ { on = !on; next } !on && NF' "$a/history-index.md" | diff - <(awk NF "$a/before")
  grep -qF '[All shifts](../../history-index.md)' "$a/2026-03-01-b/receipts/README.md"
  cp -R "$a" "$BATS_TEST_TMPDIR/once"
  bash -c '. "$1"; ns_history_table "$2"' _ "$LIB" "$a"
  diff -r "$BATS_TEST_TMPDIR/once" "$a"
}

@test "PowerShell writes the same index and the same links" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  a="$BATS_TEST_TMPDIR/archive"
  b="$BATS_TEST_TMPDIR/windows"
  history_site "$a"
  history_site "$b"
  bash -c '. "$1"; ns_history_table "$2"' _ "$LIB" "$a"
  NS_MODULE="$MODULE" NS_ROOT="$b" pwsh -NoProfile -NonInteractive -Command \
    'Import-Module $env:NS_MODULE -Force -DisableNameChecking; Update-NSHistoryTable $env:NS_ROOT'
  diff -r "$a" "$b"
}
