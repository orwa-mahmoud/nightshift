#!/usr/bin/env bats
# A record file's header is the key: value lines between its opening fences.
# The prose after the header is the body. A file with no fences has neither.

bats_require_minimum_version 1.5.0

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"

record_emit() {
  local kind="$1"
  shift
  if [ "$kind" = crlf ]; then
    printf '%s\r\n' "$@"
  else
    printf '%s\n' "$@"
  fi
}

record_prose() {
  record_emit "$1" \
    '# Keep the old export format?' \
    '' \
    'Two or three sentences of context.' \
    '' \
    'Default: kept it, because existing files still open.' \
    'Rollback: revert the export commit.' \
    'status: open'
}

record_file() {
  local dest="$1" kind="$2" note="$3" rollback="${4-}"
  {
    record_emit "$kind" \
      '---' \
      'kind: decision' \
      'id: k7q2' \
      'run: export-csv' \
      'item: ab12' \
      'status: open' \
      'by:' \
      'created: 2026-12-05 10:12 (UTC+04:00)' \
      'answered:' \
      "note: $note"
    [ -z "$rollback" ] || record_emit "$kind" "rollback: $rollback"
    record_emit "$kind" '---'
    record_prose "$kind"
  } >"$dest"
}

@test "a header field keeps everything after the first colon and space" {
  f="$BATS_TEST_TMPDIR/decision.md"
  body="$BATS_TEST_TMPDIR/body.md"
  want="$BATS_TEST_TMPDIR/body-want.md"
  record_file "$f" lf 'see: this' ''
  record_prose lf >"$want"

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" note
  [ "$status" -eq 0 ]
  [ "$output" = "see: this" ]

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" created
  [ "$status" -eq 0 ]
  [ "$output" = "2026-12-05 10:12 (UTC+04:00)" ]

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" by
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" answered
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" Default
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" "$3"' _ "$LIB" "$f" missing
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  bash -c 'set -u; . "$1"; ns_record_header_body "$2"' _ "$LIB" "$f" >"$body"
  cmp "$body" "$want"

  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" kind' _ "$LIB" "$BATS_TEST_TMPDIR/missing.md"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "a file with no header has no fields and is left unchanged" {
  plain="$BATS_TEST_TMPDIR/plain.md"
  copy="$BATS_TEST_TMPDIR/plain-copy.md"
  body="$BATS_TEST_TMPDIR/plain-body.md"
  printf '%s\n' '# Title' '' 'Default: kept it.' >"$plain"
  cp "$plain" "$copy"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" Default; ns_record_header_get "$2" kind' _ "$LIB" "$plain"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  bash -c 'set -u; . "$1"; ns_record_header_body "$2"' _ "$LIB" "$plain" >"$body"
  [ ! -s "$body" ]
  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" status open' _ "$LIB" "$plain"
  [ "$status" -ne 0 ]
  cmp "$plain" "$copy"

  printf '%s\n' '---' 'kind: decision' 'Default: kept it.' >"$plain"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" kind' _ "$LIB" "$plain"
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  printf '%s\n' '' '---' 'kind: decision' '---' >"$plain"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" kind' _ "$LIB" "$plain"
  [ "$status" -eq 0 ]
  [ -z "$output" ]

  real="$BATS_TEST_TMPDIR/real.md"
  link="$BATS_TEST_TMPDIR/link.md"
  saved="$BATS_TEST_TMPDIR/real-saved.md"
  printf '%s\n' '---' 'status: open' '---' >"$real"
  cp "$real" "$saved"
  ln -s "$real" "$link"
  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" status approved' _ "$LIB" "$link"
  [ "$status" -ne 0 ]
  cmp "$real" "$saved"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" status' _ "$LIB" "$link"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "writing one field keeps every other byte" {
  dir="$BATS_TEST_TMPDIR/kept"
  mkdir -p "$dir"
  f="$dir/decision.md"
  expect="$BATS_TEST_TMPDIR/expect.md"
  body="$BATS_TEST_TMPDIR/kept-body.md"
  want="$BATS_TEST_TMPDIR/kept-body-want.md"

  record_file "$f" lf 'see: this' ''
  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" note "$3"' _ "$LIB" "$f" 'keep: the old export'
  [ "$status" -eq 0 ]
  record_file "$expect" lf 'keep: the old export' ''
  cmp "$f" "$expect"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" note' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = "keep: the old export" ]
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" status' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = open ]

  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" rollback "$3"' _ "$LIB" "$f" 'revert the export: commit'
  [ "$status" -eq 0 ]
  record_file "$expect" lf 'keep: the old export' 'revert the export: commit'
  cmp "$f" "$expect"
  run bash -c 'set -u; . "$1"; ns_record_header_get "$2" rollback' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = "revert the export: commit" ]
  [ "$(find "$dir" -type f | wc -l | tr -d ' ')" -eq 1 ]

  record_file "$f" crlf 'see: this' ''
  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" note "$3"' _ "$LIB" "$f" 'keep: the old export'
  [ "$status" -eq 0 ]
  record_file "$expect" crlf 'keep: the old export' ''
  cmp "$f" "$expect"
  record_prose crlf >"$want"
  bash -c 'set -u; . "$1"; ns_record_header_body "$2"' _ "$LIB" "$f" >"$body"
  cmp "$body" "$want"

  short="$BATS_TEST_TMPDIR/short.md"
  short_expect="$BATS_TEST_TMPDIR/short-expect.md"
  short_body="$BATS_TEST_TMPDIR/short-body.md"
  short_want="$BATS_TEST_TMPDIR/short-want.md"
  {
    printf '%s\n' '---' 'note: see: this' '---'
    printf '%s' 'Body.'
  } >"$short"
  run bash -c 'set -u; . "$1"; ns_record_header_set "$2" note "$3"' _ "$LIB" "$short" 'keep: it'
  [ "$status" -eq 0 ]
  {
    printf '%s\n' '---' 'note: keep: it' '---'
    printf '%s' 'Body.'
  } >"$short_expect"
  cmp "$short" "$short_expect"
  bash -c 'set -u; . "$1"; ns_record_header_body "$2"' _ "$LIB" "$short" >"$short_body"
  printf '%s' 'Body.' >"$short_want"
  cmp "$short_body" "$short_want"
}

@test "a key=value run record keeps its own reader" {
  f="$BATS_TEST_TMPDIR/run-record"
  printf '%s\n' 'shift=abc' 'base=def' >"$f"
  run bash -c 'set -u; . "$1"; ns_record_get "$2" shift' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = abc ]
  run bash -c 'set -u; . "$1"; ns_record_set "$2" shift continued' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  run bash -c 'set -u; . "$1"; ns_record_get "$2" base' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = def ]
  run bash -c 'set -u; . "$1"; ns_record_get "$2" shift' _ "$LIB" "$f"
  [ "$status" -eq 0 ]
  [ "$output" = continued ]
}
