load helpers

setup_file() { seed_project_fixture standard; }

ARCHIVE_SH="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/archive-receipts.sh"
LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
ARCHIVE_PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/archive-receipts.ps1"
ARCHIVE_LOGIC="$BATS_TEST_DIRNAME/windows/archive-receipts-logic.ps1"
ARCHIVE_SKILL="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/archive/SKILL.md"
COMMANDS="$BATS_TEST_DIRNAME/../docs/commands.md"
HOW="$BATS_TEST_DIRNAME/../docs/how-it-works.md"

new_artifact() {
  local p="$BATS_TEST_TMPDIR/${1:-artifact}"
  mkdir -p "$p/.nightshift" "$p/out"
  cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json"
  : >"$p/.nightshift/.shift-armed"
  printf 'artifact\n' >"$p/.nightshift/work-mode"
  printf '%s\n' "$(cd -P "$p" && pwd)" >"$p/.nightshift/work-target"
  printf '%s' "$p"
}

@test "archive-receipts copies regular receipts and leaves live copies" {
  p="$(new_artifact copy)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'one\n' >"$p/.nightshift/receipts/20260101T000000Z-one.md"
  printf 'two\n' >"$p/.nightshift/receipts/20260101T000001Z-two.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  # The helper names the shift's folder; the receipts sit in it where they sit live.
  case "${lines[0]}" in */.nightshift/archive/2026-08-28) ;; *) echo "folder=${lines[0]}"; return 1 ;; esac
  dest="${lines[0]}/receipts"
  [ -f "$p/.nightshift/receipts/20260101T000000Z-one.md" ]
  [ -f "$p/.nightshift/receipts/20260101T000001Z-two.md" ]
  [ -f "$dest/20260101T000000Z-one.md" ]
  [ -f "$dest/20260101T000001Z-two.md" ]
  grep -qF 'one' "$dest/20260101T000000Z-one.md"
}

@test "archive-receipts skips files nested under receipts/" {
  p="$(new_artifact nested)"
  mkdir -p "$p/.nightshift/receipts/nested"
  printf 'real\n' >"$p/.nightshift/receipts/20260101T000000Z-real.md"
  printf 'nested\n' >"$p/.nightshift/receipts/nested/20260101T000000Z-nested.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  dest="$p/.nightshift/archive/2026-08-28/receipts"
  [ -f "$dest/20260101T000000Z-real.md" ]
  [ ! -e "$dest/20260101T000000Z-nested.md" ]
  grep -qF 'find "$src" -maxdepth 1 -type f' "$ARCHIVE_SH"
}

@test "archive-receipts skips hidden files and does not follow symlink receipts" {
  p="$(new_artifact hidden)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'real\n' >"$p/.nightshift/receipts/20260101T000000Z-real.md"
  printf 'dot\n' >"$p/.nightshift/receipts/.not-a-receipt"
  ln -s "$p/.nightshift/receipts/20260101T000000Z-real.md" \
    "$p/.nightshift/receipts/20260101T000000Z-link.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  dest="$p/.nightshift/archive/2026-08-28/receipts"
  [ -f "$dest/20260101T000000Z-real.md" ]
  [ ! -e "$dest/.not-a-receipt" ]
  [ ! -e "$dest/20260101T000000Z-link.md" ]
}

@test "archive-receipts is success when no receipts exist" {
  p="$(new_artifact empty)"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ ! -d "$p/.nightshift/archive/2026-08-28/receipts" ]
}

@test "archive-receipts creates no dest when receipts exist but nothing copies" {
  p="$(new_artifact empty-dir)"
  mkdir -p "$p/.nightshift/receipts"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ ! -d "$p/.nightshift/archive/2026-08-28/receipts" ]

  printf 'dot\n' >"$p/.nightshift/receipts/.not-a-receipt"
  mkdir -p "$p/.nightshift/receipts/nested"
  printf 'nested\n' >"$p/.nightshift/receipts/nested/20260101T000000Z-nested.md"
  ln -s "$p/.nightshift/receipts/nested/20260101T000000Z-nested.md" \
    "$p/.nightshift/receipts/20260101T000000Z-link.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ ! -d "$p/.nightshift/archive/2026-08-28/receipts" ]
}

@test "archive-receipts refuses a malformed date and a missing project" {
  p="$(new_artifact bad-date)"
  run bash "$ARCHIVE_SH" --project "$p" --date not-a-date
  [ "$status" -eq 1 ]
  run bash "$ARCHIVE_SH" --project /no/such/nightshift-project
  [ "$status" -eq 1 ]
}

@test "archive-receipts refuses a symlink archive path" {
  p="$(new_artifact symlink-archive)"
  mkdir -p "$p/.nightshift/receipts" "$p/outside"
  printf 'real\n' >"$p/.nightshift/receipts/20260101T000000Z-real.md"
  ln -s "$p/outside" "$p/.nightshift/archive"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 2 ]
  [ ! -e "$p/outside/receipts/20260101T000000Z-real.md" ]
}

@test "archive-receipts refuses a symlink receipts directory" {
  p="$(new_artifact symlink-recv-src)"
  mkdir -p "$p/outside"
  printf 'real\n' >"$p/outside/20260101T000000Z-real.md"
  ln -s "$p/outside" "$p/.nightshift/receipts"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 2 ]
  [ ! -d "$p/.nightshift/archive/2026-08-28/receipts" ]
}

@test "archive-receipts refuses a non-directory receipts path" {
  p="$(new_artifact receipts-file-src)"
  printf 'not-a-dir\n' >"$p/.nightshift/receipts"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 2 ]
  [ -f "$p/.nightshift/receipts" ]
  grep -qF 'not-a-dir' "$p/.nightshift/receipts"
  [ ! -d "$p/.nightshift/archive/2026-08-28/receipts" ]
}

@test "archive-receipts refuses a non-directory archive dest" {
  p="$(new_artifact dest-file)"
  mkdir -p "$p/.nightshift/receipts" "$p/.nightshift/archive/2026-08-28"
  printf 'real\n' >"$p/.nightshift/receipts/20260101T000000Z-real.md"
  printf 'unknown\n' >"$p/.nightshift/archive/2026-08-28/.shift-id"
  printf 'not-a-dir\n' >"$p/.nightshift/archive/2026-08-28/receipts"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-08-28
  [ "$status" -eq 2 ]
  grep -qF 'not-a-dir' "$p/.nightshift/archive/2026-08-28/receipts"
}

@test "Windows archive-receipts logic passes when pwsh is present" {
  [ -f "$ARCHIVE_LOGIC" ]
  grep -qF 'skip-only receipts create no archive folder' "$ARCHIVE_LOGIC"
  grep -qF 'leaves the first live receipt' "$ARCHIVE_LOGIC"
  grep -qF 'does not copy a nested receipt' "$ARCHIVE_LOGIC"
  grep -qF 'does not copy a hidden file' "$ARCHIVE_LOGIC"
  grep -qF 'does not copy a symlink receipt' "$ARCHIVE_LOGIC"
  grep -qF 'does not write through a reparse archive path' "$ARCHIVE_LOGIC"
  grep -qF 'does not copy through a reparse receipts path' "$ARCHIVE_LOGIC"
  grep -qF 'does not replace a file receipts path' "$ARCHIVE_LOGIC"
  grep -qF 'does not replace a file archive dest' "$ARCHIVE_LOGIC"
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$ARCHIVE_LOGIC"
  [ "$status" -eq 0 ]
}

# ---------------------------------------------------------------------------------------------
# Where a shift is filed is the owner's; that it stays inside the state area is not. The shift id
# names the files either way, so nothing collides and an old default-path history stays findable.

arch_rules() { # <project> <jq-expression>
  jq "$2" "$1/.nightshift/rules.json" >"$1/r.json"
  mv "$1/r.json" "$1/.nightshift/rules.json"
}

@test "a custom archive root is honoured and stays inside the state area" {
  p="$(new_project arch-root)"
  arch_rules "$p" '.archive.root = "history"'
  mkdir -p "$p/.nightshift/receipts"
  printf 'one\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/history/2026-09-05/receipts/morning-2026-09-05-abc.md" ]
  [ ! -d "$p/.nightshift/archive/2026-09-05" ]
  # The live copy stays where progress and recovery still look for it.
  [ -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
}

@test "the shift layout gives each shift its own directory" {
  p="$(new_project arch-layout)"
  arch_rules "$p" '.archive.layout = "shift"'
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T00:00:00Z","source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools"}\n' \
    >"$p/.nightshift/shift-policy.json"
  mkdir -p "$p/.nightshift/receipts"
  printf 'one\n' >"$p/.nightshift/receipts/morning-2026-09-05-9f2c40ab77e51d63.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -d "$p/.nightshift/archive/shift-9f2c40ab77e51d63/receipts" ]
  [ ! -d "$p/.nightshift/archive/2026-09-05" ]
}

@test "a root that would leave the state area is refused, not followed" {
  for bad in "../escape" "/tmp/elsewhere" "sub/../../out"; do
    p="$(new_project "arch-escape-$(printf '%s' "$bad" | tr -c 'a-z' -)")"
    arch_rules "$p" ".archive.root = \"$bad\""
    mkdir -p "$p/.nightshift/receipts"
    printf 'one\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
    run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
    [ "$status" -eq 2 ] || { echo "$bad was not refused"; return 1; }
    printf '%s\n' "$output" | grep -qF 'inside .nightshift/'
  done
}

@test "a symlinked archive root is refused" {
  p="$(new_project arch-symlink)"
  arch_rules "$p" '.archive.root = "linked"'
  mkdir -p "$BATS_TEST_TMPDIR/outside"
  ln -s "$BATS_TEST_TMPDIR/outside" "$p/.nightshift/linked"
  mkdir -p "$p/.nightshift/receipts"
  printf 'one\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 2 ]
  [ -z "$(ls -A "$BATS_TEST_TMPDIR/outside")" ]
}

@test "an archive root reached through a link anywhere along it is refused" {
  # The escape is not a link at the root: it is a link on the way to it. `linked/history` is an
  # ordinary directory name and would pass a check that only looked at its last component.
  p="$(new_project arch-intermediate)"
  arch_rules "$p" '.archive.root = "linked/history"'
  mkdir -p "$BATS_TEST_TMPDIR/outside-intermediate"
  ln -s "$BATS_TEST_TMPDIR/outside-intermediate" "$p/.nightshift/linked"
  mkdir -p "$p/.nightshift/receipts"
  printf 'one\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 2 ]
  [ -z "$(ls -A "$BATS_TEST_TMPDIR/outside-intermediate")" ]
  # And the source it refused to file is still where it was.
  [ -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
}

@test "a dangling link, a file in the way and the live records are all refused as roots" {
  p="$(new_project arch-unsafe-roots)"
  mkdir -p "$p/.nightshift/receipts"
  ln -s "$BATS_TEST_TMPDIR/never-created" "$p/.nightshift/dangling"
  printf 'not a directory\n' >"$p/.nightshift/afile"
  for bad in "dangling/history" "afile" "afile/history" "receipts" ".hidden"; do
    arch_rules "$p" ".archive.root = \"$bad\""
    run bash -c '. "$1"; ns_archive_root "$2"' _ "$LIB" "$p"
    [ "$status" -eq 2 ] || { echo "$bad resolved to $output"; return 1; }
  done
  # A sibling whose name merely starts the same way is an ordinary directory and is allowed.
  arch_rules "$p" '.archive.root = "archive-old"'
  run bash -c '. "$1"; ns_archive_root "$2"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = "$p/.nightshift/archive-old" ]
}

@test "a link where a record is about to land is refused before anything is written" {
  p="$(new_project arch-leaf-link)"
  target="$BATS_TEST_TMPDIR/leaf-target.md"
  printf 'original\n' >"$target"
  run bash -c '. "$1"; ns_archive_dest "$2"' _ "$LIB" "$p/.nightshift/fresh.md"
  [ "$status" -eq 0 ]
  ln -s "$target" "$p/.nightshift/planted.md"
  run bash -c '. "$1"; ns_archive_dest "$2"' _ "$LIB" "$p/.nightshift/planted.md"
  [ "$status" -eq 2 ]
  [ "$(cat "$target")" = original ]
  mkdir -p "$p/.nightshift/adir"
  run bash -c '. "$1"; ns_archive_dest "$2"' _ "$LIB" "$p/.nightshift/adir"
  [ "$status" -eq 2 ]
}

@test "a planted link at a record's archived name keeps the source and files nothing through it" {
  p="$(new_project arch-planted-leaf)"
  mkdir -p "$p/.nightshift/receipts" "$p/.nightshift/archive/2026-09-05/receipts"
  printf 'the real record\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  # A link whose target already holds the same bytes: following it would read back as a faithful
  # copy and the live record would be retired into a file outside the archive.
  outside="$BATS_TEST_TMPDIR/planted-target.md"
  printf 'the real record\n' >"$outside"
  printf 'unknown\n' >"$p/.nightshift/archive/2026-09-05/.shift-id"
  ln -s "$outside" "$p/.nightshift/archive/2026-09-05/receipts/morning-2026-09-05-abc.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'in the way of its archived copy'
  [ -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ -L "$p/.nightshift/archive/2026-09-05/receipts/morning-2026-09-05-abc.md" ]
  [ "$(cat "$outside")" = 'the real record' ]
}

@test "filing the same day twice adds nothing twice and overwrites no earlier record" {
  p="$(new_project arch-twice)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'first\n' >"$p/.nightshift/receipts/morning-2026-09-05-aaa.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  # A second shift the same day files beside the first, not over it.
  printf 'second\n' >"$p/.nightshift/receipts/morning-2026-09-05-bbb.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05/receipts"
  [ "$(cat "$d/morning-2026-09-05-aaa.md")" = first ]
  [ "$(cat "$d/morning-2026-09-05-bbb.md")" = second ]
  [ "$(find "$d" -name 'morning-*' | wc -l | tr -d ' ')" -eq 2 ]
}

@test "a history filed under the default root is still there after the root changes" {
  p="$(new_project arch-both)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'old\n' >"$p/.nightshift/receipts/morning-2026-09-04-old.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-04
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/archive/2026-09-04/receipts/morning-2026-09-04-old.md" ]
  # The owner moves the root; nothing already filed is touched or lost.
  arch_rules "$p" '.archive.root = "history"'
  printf 'new\n' >"$p/.nightshift/receipts/morning-2026-09-05-new.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/history/2026-09-05/receipts/morning-2026-09-05-new.md" ]
  [ -f "$p/.nightshift/archive/2026-09-04/receipts/morning-2026-09-04-old.md" ]
}

@test "the ledger and the policy are filed where the receipts are" {
  p="$(new_project arch-together)"
  arch_rules "$p" '.archive.root = "history"'
  rm -f "$p/.nightshift/.shift-armed"
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T00:00:00Z","source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools"}\n' \
    >"$p/.nightshift/shift-policy.json"
  bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/evidence.sh" --project "$p" init >/dev/null
  printf '{"schemaVersion":1}\n' >>"$p/.nightshift/evidence/findings.jsonl"
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/evidence-archive.sh" \
    --project "$p" --shift-id 9f2c40ab77e51d63
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF '/.nightshift/history/'
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/shift-policy.sh" --project "$p" archive
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF '/.nightshift/history/'
}

# Both twins archive the ledger; both have to say where it went. The Windows one was written as
# `exit (Invoke-NSEvidenceArchive ...)`, which made the path part of the expression's value, so it
# archived correctly and printed nothing at all.
@test "both twins name the archived ledger" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  posix="$(new_project arch-twin-posix)"
  win="$(new_project arch-twin-win)"
  for p in "$posix" "$win"; do
    rm -f "$p/.nightshift/.shift-armed"
    bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/evidence.sh" --project "$p" init >/dev/null
    printf '{"schemaVersion":1}\n' >>"$p/.nightshift/evidence/findings.jsonl"
  done

  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/evidence-archive.sh" \
    --project "$posix" --shift-id 9f2c40ab77e51d63
  [ "$status" -eq 0 ]
  a="$(printf '%s\n' "$output" | tail -1)"

  run pwsh -NoProfile -NonInteractive -File \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/evidence-archive.ps1" \
    -Project "$win" -ShiftId 9f2c40ab77e51d63
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  b="$(printf '%s\n' "$output" | tail -1)"

  # Same name, each under its own workspace, and neither is empty.
  [ -n "$a" ] && [ -n "$b" ]
  [ "${a##*/}" = "${b##*/}" ]
  [ -f "$a" ] && [ -f "$b" ]
  # The live ledger is emptied on both, which is the other half of archiving it.
  [ ! -s "$posix/.nightshift/evidence/findings.jsonl" ]
  [ ! -s "$win/.nightshift/evidence/findings.jsonl" ]
}

# ---------------------------------------------------------------------------------------------
# A record leaves live storage because its shift is closed and its archived copy verified — never
# because of what it is called, and never while the shift is still running.

closed() { # <project> — the shift ended
  rm -f "$1/.nightshift/.shift-armed"
  : >"$1/.nightshift/.ended"
}

@test "an armed shift keeps every live record" {
  p="$(new_project rot-armed)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'morning\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  printf 'item\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  printf '# Shift report\n' >"$p/.nightshift/shift-report.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  # Filed, and still live: a running shift reads its own receipts.
  [ -f "$p/.nightshift/archive/2026-09-05/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
  [ -f "$p/.nightshift/shift-report.md" ]
}

@test "a closed shift retires the records it was told are closed, and only those" {
  p="$(new_project rot-closed)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'morning\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  printf 'item\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  printf '# Shift report\n\n## P01\n\ndone.\n' >"$p/.nightshift/shift-report.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 \
    --retire morning-2026-09-05-abc.md --retire 2026-09-05-an-item.md --retire shift-report.md
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05"
  [ -f "$d/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$d/receipts/2026-09-05-an-item.md" ]
  [ -f "$d/shift-report.md" ]
  # The archived copies are what the live ones were.
  [ "$(cat "$d/receipts/2026-09-05-an-item.md")" = item ]
  [ "$(head -1 "$d/shift-report.md")" = '# Shift report' ]
  # And live storage is clear for the next shift.
  [ ! -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ ! -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
  [ ! -f "$p/.nightshift/shift-report.md" ]
}

@test "an ended shift still holding open work keeps what that work needs" {
  # STOP and the deadline both end a shift with work still open, so a terminal marker is not
  # evidence that any particular record is finished with.
  p="$(new_project rot-open-work)"
  mkdir -p "$p/.nightshift/receipts"
  printf '## Items\n- [x] **P01 done.**\n- [ ] **P02 open, and its baseline is receipts/baseline.md.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf 'the P02 baseline\n' >"$p/.nightshift/receipts/baseline.md"
  printf 'morning\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  printf '# Shift report\n' >"$p/.nightshift/shift-report.md"
  closed "$p"

  # Told nothing, it retires nothing: every record is still where the open item can reach it.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/receipts/baseline.md" ]
  [ -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$p/.nightshift/shift-report.md" ]
  [ -f "$p/.nightshift/archive/2026-09-05/receipts/baseline.md" ]

  # Told which record is closed, it retires that one and leaves the open item's baseline alone.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ]
  [ ! -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$p/.nightshift/receipts/baseline.md" ]
  [ "$(cat "$p/.nightshift/receipts/baseline.md")" = 'the P02 baseline' ]
}

@test "an ended shift retires ticked receipts even when Archive names none" {
  p="$(new_project rot-ticked-bare)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Fix the resolver.**\n- [ ] **2. Trim the bundle.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. Fix the resolver.\n\nDone.\n' >"$r/1-fix-the-resolver.md"
  printf '# 2. Trim the bundle.\n\nStill open.\n' >"$r/2-trim-the-bundle.md"
  printf 'morning\n' >"$r/morning-2026-09-05-abc.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ ! -f "$r/1-fix-the-resolver.md" ]
  [ -f "$p/.nightshift/archive/2026-09-05/receipts/1-fix-the-resolver.md" ]
  # The open item's receipt stays live with its text, and only there.
  grep -qxF '# 2. Trim the bundle.' "$r/2-trim-the-bundle.md"
  grep -qxF 'Still open.' "$r/2-trim-the-bundle.md"
  [ ! -e "$p/.nightshift/archive/2026-09-05/receipts/2-trim-the-bundle.md" ]
  [ -f "$r/morning-2026-09-05-abc.md" ]
}

@test "a ticked item's receipt leaves, an open item's stays live only, and each index says so" {
  # A shift that ended with work still open: items 1 and 2 are done, item 3 is not. The receipt of
  # an open item is not filed: it stays exactly where the next shift will keep writing it.
  p="$(new_project rot-open-receipt)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Fix the resolver.**\n- [x] **2. Cover the parser.**\n- [ ] **3. Trim the bundle.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. Fix the resolver.\n\nDone.\n\n**Usage:** input 100 · output 20\n  Source: claude claude-opus-5, cumulative counters, segments 1; exact: 100 / 0 / 0 / 20 / 0\n**Duration:** 10m 00s\n' \
    >"$r/1-fix-the-resolver.md"
  printf '# 2. Cover the parser.\n\nDone.\n\n**Duration:** 5m 00s\n' >"$r/2-cover-the-parser.md"
  printf '# 3. Trim the bundle.\n\nIn progress: the loader is measured, the chunks are not.\n' \
    >"$r/3-trim-the-bundle.md"
  printf 'morning\n' >"$r/morning-2026-09-05-abc.md"
  bash -c '. "$1"; shift; ns_receipts_write_index "$@"' _ "$LIB" "$p"
  grep -qF '| 3. Trim the bundle. | open |' "$r/README.md"
  closed "$p"

  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 \
    --retire 1-fix-the-resolver.md --retire 2-cover-the-parser.md --retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ]

  d="$p/.nightshift/archive/2026-09-05/receipts"
  [ -f "$d/1-fix-the-resolver.md" ]
  [ -f "$d/2-cover-the-parser.md" ]
  [ -f "$d/morning-2026-09-05-abc.md" ]
  [ ! -f "$r/1-fix-the-resolver.md" ]
  [ ! -f "$r/2-cover-the-parser.md" ]
  # The open item's receipt stays live with its narrative, and has no filed copy.
  grep -qxF '# 3. Trim the bundle.' "$r/3-trim-the-bundle.md"
  grep -qxF 'In progress: the loader is measured, the chunks are not.' "$r/3-trim-the-bundle.md"
  [ ! -e "$d/3-trim-the-bundle.md" ]

  # Each index lists what its own folder holds, and the archived one carries the measurements.
  grep -qF '| 3. Trim the bundle. | open |' "$r/README.md"
  ! grep -qF 'Fix the resolver' "$r/README.md" || false
  ! grep -qF 'Cover the parser' "$r/README.md" || false
  grep -qF '# Receipts — 2026-09-05' "$d/README.md"
  grep -qF '| 1. Fix the resolver. | ticked | — | **input 100 · cache_write 0 · cache_read 0 · output 20 · reasoning 0** | **10m 0s working** | [./1-fix-the-resolver.md](./1-fix-the-resolver.md) |' \
    "$d/README.md"
  grep -qF '| 2. Cover the parser. | ticked |' "$d/README.md"
  ! grep -qF 'Trim the bundle' "$d/README.md" || false
  # The shift summary is linked above the table, never listed as an item, and only from the folder
  # that holds it.
  grep -qF 'Shift summary: [morning-2026-09-05-abc.md](./morning-2026-09-05-abc.md)' "$d/README.md"
  [ "$(grep -n '^Shift summary:' "$d/README.md" | cut -d: -f1)" -lt "$(grep -n '^| Item |' "$d/README.md" | cut -d: -f1)" ]
  ! grep -qF '| morning-' "$d/README.md" || false
  ! grep -qF 'morning-2026-09-05-abc.md' "$r/README.md" || false
}

@test "a ticked item's evidence folder is filed beside its receipt, and an open item's stays live" {
  p="$(new_project evidence-folder)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r/1-restyle-the-page/shots" "$r/2-trim-the-bundle"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Restyle the page.**\n  - Evidence: before/after screenshots\n- [ ] **2. Trim the bundle.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. Restyle the page.\n\n## Evidence\n\n![before](./1-restyle-the-page/before.png)\n![after](1-restyle-the-page/shots/after.png)\n- Recording: unavailable — no screen recorder on this machine\n' \
    >"$r/1-restyle-the-page.md"
  printf 'PNG-before' >"$r/1-restyle-the-page/before.png"
  printf 'PNG-after' >"$r/1-restyle-the-page/shots/after.png"
  printf '# 2. Trim the bundle.\n\nIn progress.\n' >"$r/2-trim-the-bundle.md"
  printf 'sizes\n' >"$r/2-trim-the-bundle/sizes.txt"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  d="$p/.nightshift/archive/2026-09-05/receipts"
  [ "$(cat "$d/1-restyle-the-page/before.png")" = PNG-before ]
  [ "$(cat "$d/1-restyle-the-page/shots/after.png")" = PNG-after ]
  # Every link the filed receipt makes into its folder resolves from where the receipt now sits.
  grep -qF '](./1-restyle-the-page/before.png)' "$d/1-restyle-the-page.md"
  grep -qF '](1-restyle-the-page/shots/after.png)' "$d/1-restyle-the-page.md"
  for link in ./1-restyle-the-page/before.png 1-restyle-the-page/shots/after.png; do [ -f "$d/$link" ]; done
  grep -qF 'Recording: unavailable — no screen recorder on this machine' "$d/1-restyle-the-page.md"
  # It retires with its receipt; the open item keeps its folder live, unfiled.
  [ ! -e "$r/1-restyle-the-page.md" ]
  [ ! -e "$r/1-restyle-the-page" ]
  [ -f "$r/2-trim-the-bundle/sizes.txt" ]
  [ ! -e "$d/2-trim-the-bundle" ]
  # Each index links the evidence its own folder holds.
  grep -qF '| [./1-restyle-the-page.md](./1-restyle-the-page.md) · [evidence](./1-restyle-the-page/) |' "$d/README.md"
  grep -qF '| [./2-trim-the-bundle.md](./2-trim-the-bundle.md) · [evidence](./2-trim-the-bundle/) |' "$r/README.md"
}

@test "an evidence folder that cannot be filed whole stays live with its receipt's copy filed" {
  p="$(new_project evidence-partial)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r/1-restyle-the-page"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Restyle the page.**\n' >"$p/.nightshift/punch-list.md"
  printf '# 1. Restyle the page.\n\n![before](./1-restyle-the-page/before.png)\n' >"$r/1-restyle-the-page.md"
  printf 'PNG-before' >"$r/1-restyle-the-page/before.png"
  printf 'outside\n' >"$BATS_TEST_TMPDIR/outside.txt"
  ln -s "$BATS_TEST_TMPDIR/outside.txt" "$r/1-restyle-the-page/linked.txt"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05/receipts"
  [ -f "$d/1-restyle-the-page/before.png" ]
  [ ! -e "$d/1-restyle-the-page/linked.txt" ]
  # A link is never followed, so the folder is not whole and nothing in it is lost.
  [ -f "$r/1-restyle-the-page/before.png" ]
  [[ "$output" == *'1-restyle-the-page/ (not every file in it could be filed)'* ]] || { printf '%s\n' "$output"; return 1; }
}

@test "a folder a receipt links to, under another name, is filed with it and the links resolve" {
  p="$(new_project evidence-linked)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r/before-after/shots" "$r/1-restyle-the-page" "$r/2-trim-the-bundle" \
    "$r/3-cover-the-parser" "$r/notes" "$r/figures" "$r/fenced-only" "$r/coded"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Restyle the page.**\n- [ ] **2. Trim the bundle.**\n- [x] **3. Cover the parser.**\n' \
    >"$p/.nightshift/punch-list.md"
  cat >"$r/1-restyle-the-page.md" <<'EOF'
# 1. Restyle the page.

![before](./before-after/before.png)
![after](before-after/shots/after.png)
Own: [own](./1-restyle-the-page/own.txt)
Open: [sizes](./2-trim-the-bundle/sizes.txt)
Kept: [note](./3-cover-the-parser/note.txt)
Neighbour: [parser](./3-cover-the-parser.md)
Decision: [parking](../parking-lot.md)

The name `./coded/secret.txt` is just a name.

```
[skip](./fenced-only/secret.txt)
```
EOF
  cat >"$r/3-cover-the-parser.md" <<'EOF'
# 3. Cover the parser.

See [the shot](./before-after/before.png) and [the note](notes/readme.txt).
Counts: [figures][fig]

[fig]: ./figures/count.txt
EOF
  printf '# 2. Trim the bundle.\n\nIn progress.\n' >"$r/2-trim-the-bundle.md"
  printf 'PNG-before' >"$r/before-after/before.png"
  printf 'PNG-after' >"$r/before-after/shots/after.png"
  printf 'own' >"$r/1-restyle-the-page/own.txt"
  printf 'sizes' >"$r/2-trim-the-bundle/sizes.txt"
  printf 'kept' >"$r/3-cover-the-parser/note.txt"
  printf 'note' >"$r/notes/readme.txt"
  printf 'count' >"$r/figures/count.txt"
  printf 'fenced' >"$r/fenced-only/secret.txt"
  printf 'coded' >"$r/coded/secret.txt"
  printf '# Parking\n' >"$p/.nightshift/parking-lot.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  d="$p/.nightshift/archive/2026-09-05/receipts"

  # A folder under another name moves with the receipt, and the link still names it.
  [ "$(cat "$d/before-after/before.png")" = PNG-before ]
  [ "$(cat "$d/before-after/shots/after.png")" = PNG-after ]
  [ "$(cat "$d/notes/readme.txt")" = note ]
  [ "$(cat "$d/figures/count.txt")" = count ]
  [ "$(cat "$d/1-restyle-the-page/own.txt")" = own ]
  [ "$(cat "$d/3-cover-the-parser/note.txt")" = kept ]
  grep -qF '](./before-after/before.png)' "$d/1-restyle-the-page.md"
  grep -qF '](before-after/shots/after.png)' "$d/1-restyle-the-page.md"
  grep -qF '](notes/readme.txt)' "$d/3-cover-the-parser.md"
  grep -qF '[fig]: ./figures/count.txt' "$d/3-cover-the-parser.md"
  grep -qF '](./3-cover-the-parser/note.txt)' "$d/1-restyle-the-page.md"
  grep -qF '](./3-cover-the-parser.md)' "$d/1-restyle-the-page.md"
  for link in ./before-after/before.png before-after/shots/after.png notes/readme.txt \
    ./figures/count.txt ./1-restyle-the-page/own.txt ./3-cover-the-parser/note.txt \
    ./3-cover-the-parser.md; do
    ( cd "$d" && [ -f "$link" ] ) || { printf 'unresolved %s\n' "$link"; return 1; }
  done
  [ ! -e "$r/before-after" ]
  [ ! -e "$r/notes" ]
  [ ! -e "$r/figures" ]
  [ ! -e "$r/1-restyle-the-page" ]
  [ ! -e "$r/1-restyle-the-page.md" ]
  [ ! -e "$r/3-cover-the-parser" ]
  [ ! -e "$r/3-cover-the-parser.md" ]

  # A folder named after a receipt that stayed live stays live. The link climbs back to it.
  [ "$(cat "$r/2-trim-the-bundle/sizes.txt")" = sizes ]
  [ -f "$r/2-trim-the-bundle.md" ]
  [ ! -e "$d/2-trim-the-bundle" ]
  grep -qF '(../../../receipts/2-trim-the-bundle/sizes.txt)' "$d/1-restyle-the-page.md"
  ( cd "$d" && [ -f ../../../receipts/2-trim-the-bundle/sizes.txt ] ) || {
    echo "the open item's evidence is unreachable"; return 1;
  }

  # A link in a fence or a code span is not a link, and a climb out of the folder is not a folder.
  [ "$(cat "$r/fenced-only/secret.txt")" = fenced ]
  [ "$(cat "$r/coded/secret.txt")" = coded ]
  [ ! -e "$d/fenced-only" ]
  [ ! -e "$d/coded" ]
  grep -qF '[skip](./fenced-only/secret.txt)' "$d/1-restyle-the-page.md"
  grep -qF '`./coded/secret.txt`' "$d/1-restyle-the-page.md"
  grep -qF '(../../../parking-lot.md)' "$d/1-restyle-the-page.md"
  ( cd "$d" && [ -f ../../../parking-lot.md ] ) || { echo "the parking lot is unreachable"; return 1; }
  if printf '%s\n' "$output" | grep -qF 'fenced-only/'; then printf '%s\n' "$output"; return 1; fi
  if printf '%s\n' "$output" | grep -qF 'coded/'; then printf '%s\n' "$output"; return 1; fi
}

@test "the live index goes away when nothing is left to list" {
  p="$(new_project rot-index-gone)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Fix the resolver.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. Fix the resolver.\n\nDone.\n' >"$r/1-fix-the-resolver.md"
  bash -c '. "$1"; shift; ns_receipts_write_index "$@"' _ "$LIB" "$p"
  [ -f "$r/README.md" ]
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 1-fix-the-resolver.md
  [ "$status" -eq 0 ]
  [ ! -e "$r/README.md" ]
  [ ! -e "$r/1-fix-the-resolver.md" ]
  grep -qF '| 1. Fix the resolver. | ticked |' "$p/.nightshift/archive/2026-09-05/receipts/README.md"
}

@test "a name this run did not file is refused rather than passed over" {
  p="$(new_project rot-unmatched)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'item\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-never-existed.md
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'this run filed no such record'
  printf '%s\n' "$output" | grep -qF '2026-09-05-never-existed.md'
  [ -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
}

@test "a usage folder is filed whole, retired once filed, and refused only when it was not filed" {
  p="$(new_project rot-usage)"
  mkdir -p "$p/.nightshift/usage-aaaa" "$p/.nightshift/usage-bbbb"
  printf 'seg a\n' >"$p/.nightshift/usage-aaaa/segments.tsv"
  printf 'marks a\n' >"$p/.nightshift/usage-aaaa/marks.tsv"
  printf 'seg b\n' >"$p/.nightshift/usage-bbbb/segments.tsv"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire usage-aaaa
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05"
  # Every record in each folder is filed and verified.
  [ "$(cat "$d/usage-aaaa/segments.tsv")" = 'seg a' ]
  [ "$(cat "$d/usage-aaaa/marks.tsv")" = 'marks a' ]
  [ "$(cat "$d/usage-bbbb/segments.tsv")" = 'seg b' ]
  # A closed shift's readings leave live storage once filed, named or not, and a name reads as retired.
  [ ! -e "$p/.nightshift/usage-aaaa" ]
  [ ! -e "$p/.nightshift/usage-bbbb" ]
  if printf '%s\n' "$output" | grep -qF 'this run filed no such record'; then echo "$output"; return 1; fi

  # A folder holding a record that cannot be filed stays live, whole, and naming it is refused.
  mkdir -p "$p/.nightshift/usage-cccc" "$d/usage-cccc"
  printf 'seg c\n' >"$p/.nightshift/usage-cccc/segments.tsv"
  printf 'marks c\n' >"$p/.nightshift/usage-cccc/marks.tsv"
  printf 'a different record\n' >"$d/usage-cccc/segments.tsv"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire usage-cccc
  [ "$status" -eq 0 ]
  [ "$(cat "$p/.nightshift/usage-cccc/segments.tsv")" = 'seg c' ]
  [ "$(cat "$p/.nightshift/usage-cccc/marks.tsv")" = 'marks c' ]
  printf '%s\n' "$output" | grep -qF 'usage-cccc (not every record in it could be filed)'
  printf '%s\n' "$output" | grep -qF 'this run filed no such record'
  printf '%s\n' "$output" | grep -qxF '  usage-cccc'
}

@test "retiring is refused outright while the shift is armed or has not ended" {
  p="$(new_project rot-not-ended)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'item\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  # new_project leaves the shift armed, the way Start does.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'while the shift is armed'
  [ -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]

  # Disarmed but never ended: the shift is not over, so nothing of it is closed either.
  rm -f "$p/.nightshift/.shift-armed"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'before the shift has ended'
  [ -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
}

@test "--retire takes a record name, never a path out of the archive" {
  p="$(new_project rot-badname)"
  mkdir -p "$p/.nightshift/receipts"
  closed "$p"
  for bad in "../escape.md" "sub/x.md" ".hidden.md" ""; do
    run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire "$bad"
    [ "$status" -eq 1 ] || { echo "$bad was accepted"; return 1; }
  done
}

@test "the archived report still reaches the records that stayed live" {
  p="$(new_project rot-links)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'the baseline\n' >"$p/.nightshift/receipts/baseline.md"
  printf '# Parking\n\n## A live decision\n' >"$p/.nightshift/parking-lot.md"
  printf '# Snag\n\n- a finding\n' >"$p/.nightshift/snag-log.md"
  # A real project deliverable beside the state directory, the way a workspace holds its repo.
  mkdir -p "$p/claude-nightshift"
  printf '# The deliverable\n' >"$p/claude-nightshift/README.md"
  cat >"$p/.nightshift/shift-report.md" <<'REPORT'
# Shift report

The baseline is [here](receipts/baseline.md) and the decision is in
[parking-lot.md](parking-lot.md#a-live-decision), with the finding in [snag-log.md](snag-log.md).
The deliverable itself: [the README](../claude-nightshift/README.md).
Unrelated: [the docs](https://example.invalid/x), [an output](../out/build.log), [root](/etc/hosts).

```
[not a link](parking-lot.md)
```

[ref]: ../claude-nightshift/README.md "the same deliverable, by reference"
REPORT
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire baseline.md
  [ "$status" -eq 0 ]

  d="$p/.nightshift/archive/2026-09-05"
  # Every link in the archived page resolves from where that page now sits.
  ( cd "$d" && [ -f receipts/baseline.md ] ) || { echo "the travelled record moved out of reach"; return 1; }
  ( cd "$d" && [ -f ../../parking-lot.md ] ) || { echo "the live decision is unreachable"; return 1; }
  ( cd "$d" && [ -f ../../snag-log.md ] ) || { echo "the live snag log is unreachable"; return 1; }
  grep -qF '(../../parking-lot.md#a-live-decision)' "$d/shift-report.md"
  grep -qF '(receipts/baseline.md)' "$d/shift-report.md"
  # Nothing else is touched: an external link, a path outside the state area, an absolute path,
  # and a fenced block all read exactly as written.
  grep -qF '(https://example.invalid/x)' "$d/shift-report.md"
  grep -qF '(/etc/hosts)' "$d/shift-report.md"
  grep -qF '[not a link](parking-lot.md)' "$d/shift-report.md"
  # A link that already climbed out of the state area climbed from the report's own directory,
  # and the report is two levels deeper now. The project deliverable it names still resolves.
  ( cd "$d" && [ -f ../../../claude-nightshift/README.md ] ) \
    || { echo "the project deliverable is unreachable from the archived report"; return 1; }
  grep -qF '(../../../claude-nightshift/README.md)' "$d/shift-report.md"
  grep -qF ': ../../../claude-nightshift/README.md "the same deliverable, by reference"' "$d/shift-report.md"
  grep -qF '(../../../out/build.log)' "$d/shift-report.md"

  # The repointed page is the only copy filed.
  [ ! -e "$d/shift-report.original.md" ]
  [ "$(find "$p/.nightshift/archive" -name '*.original.md' | wc -l | tr -d ' ')" -eq 0 ]
}

@test "a filed receipt reaches its index, its filed neighbours and what stayed live" {
  # Receipts link to each other by bare name, because they were written side by side. Filed, they
  # are still side by side; a record that was not filed, the open item's receipt included, has to
  # be reached back through the archive.
  p="$(new_project rot-sibling-links)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf 'Date: 2026-09-05\n\n## Items\n- [x] **1. Fix the resolver.**\n- [x] **2. Cover the parser.**\n- [ ] **3. Trim the bundle.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. Fix the resolver.\n\nNext: [2. Cover the parser.](./2-cover-the-parser.md), and\n[3. Trim the bundle.](./3-trim-the-bundle.md) is still open. Index: [receipts](./README.md).\nDecision: [the parking lot](../parking-lot.md).\n' \
    >"$r/1-fix-the-resolver.md"
  printf '# 2. Cover the parser.\n\nBack to [the resolver](1-fix-the-resolver.md).\n' \
    >"$r/2-cover-the-parser.md"
  printf '# 3. Trim the bundle.\n\nIn progress.\n' >"$r/3-trim-the-bundle.md"
  printf '# Morning\n\nThe index of this shift: [receipts](./README.md).\n' \
    >"$r/morning-2026-09-05-abc.md"
  printf '# Parking\n' >"$p/.nightshift/parking-lot.md"
  closed "$p"

  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 \
    --retire 1-fix-the-resolver.md --retire 2-cover-the-parser.md --retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05/receipts"

  # The index of the folder it landed in, not the one it was written beside.
  grep -qF '(./README.md)' "$d/morning-2026-09-05-abc.md"
  ( cd "$d" && [ -f ./README.md ] ) || { echo "the archived index is unreachable"; return 1; }

  # A neighbour that travelled with it is still a neighbour, written with or without ./.
  grep -qF '(./2-cover-the-parser.md)' "$d/1-fix-the-resolver.md"
  ( cd "$d" && [ -f ./2-cover-the-parser.md ] ) || { echo "a filed neighbour is unreachable"; return 1; }
  grep -qF '(1-fix-the-resolver.md)' "$d/2-cover-the-parser.md"

  # The open item's receipt stayed live, so the link climbs back to it.
  grep -qF '(../../../receipts/3-trim-the-bundle.md)' "$d/1-fix-the-resolver.md"
  ( cd "$d" && [ -f ../../../receipts/3-trim-the-bundle.md ] ) || { echo "the live open receipt is unreachable"; return 1; }
  [ ! -e "$d/3-trim-the-bundle.md" ]
  # And a link that already climbed out of receipts/ climbed from there, not from the archive.
  grep -qF '(../../../parking-lot.md)' "$d/1-fix-the-resolver.md"
  ( cd "$d" && [ -f ../../../parking-lot.md ] ) || { echo "the live parking lot is unreachable"; return 1; }
}

@test "a report whose links all travelled is filed unchanged, with no second copy" {
  p="$(new_project rot-links-nochange)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'the baseline\n' >"$p/.nightshift/receipts/baseline.md"
  printf '# Shift report\n\nOnly [the baseline](receipts/baseline.md) is linked.\n' \
    >"$p/.nightshift/shift-report.md"
  before="$(cksum <"$p/.nightshift/shift-report.md")"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire baseline.md
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05"
  [ "$(cksum <"$d/shift-report.md")" = "$before" ]
  [ ! -e "$d/shift-report.original.md" ]
}

@test "filing a relocated report twice neither duplicates it nor calls it a clash" {
  p="$(new_project rot-links-repeat)"
  mkdir -p "$p/.nightshift/receipts"
  printf '# Parking\n' >"$p/.nightshift/parking-lot.md"
  printf '# Shift report\n\n[the decision](parking-lot.md)\n' >"$p/.nightshift/shift-report.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-05"
  relocated="$(cksum <"$d/shift-report.md")"

  # The archived page differs from the live one by design, so a second run must recognise it
  # rather than report two different records under one name.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qvF 'a different record is already filed'
  [ "$(cksum <"$d/shift-report.md")" = "$relocated" ]
  [ -f "$p/.nightshift/shift-report.md" ]

  # The live report, repointed for the archive, reads as the filed one, so naming it closed still
  # retires the live copy, and no second copy is ever written.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire shift-report.md
  [ "$status" -eq 0 ]
  [ ! -f "$p/.nightshift/shift-report.md" ]
  [ "$(cksum <"$d/shift-report.md")" = "$relocated" ]
  [ ! -e "$d/shift-report.original.md" ]
}

@test "Windows files to the same place, retires the same record and relocates the same links" {
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  build() { # <project>
    mkdir -p "$1/.nightshift/receipts"
    cp "$RULES_TEMPLATE" "$1/.nightshift/rules.json"
    jq '.archive.root = "history" | .archive.layout = "date"' "$1/.nightshift/rules.json" >"$1/r.json"
    mv "$1/r.json" "$1/.nightshift/rules.json"
    printf 'the baseline\n' >"$1/.nightshift/receipts/baseline.md"
    printf 'morning\n' >"$1/.nightshift/receipts/morning-2026-09-05-abc.md"
    printf '# Parking\n' >"$1/.nightshift/parking-lot.md"
    printf '# Report\n\n[base](receipts/baseline.md) and [decision](parking-lot.md#x)\n' \
      >"$1/.nightshift/shift-report.md"
    : >"$1/.nightshift/.ended"
  }
  posix="$BATS_TEST_TMPDIR/parity-posix"
  windows="$BATS_TEST_TMPDIR/parity-windows"
  build "$posix"
  build "$windows"

  run bash "$ARCHIVE_SH" --project "$posix" --date 2026-09-05 --retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ]
  run pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" \
    -Project "$windows" -Date 2026-09-05 -Retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }

  # The configured root is honoured on both, so neither writes under the hardcoded archive/.
  [ -d "$posix/.nightshift/history/2026-09-05" ]
  [ -d "$windows/.nightshift/history/2026-09-05" ]
  [ ! -e "$windows/.nightshift/archive" ]
  run diff -r "$posix/.nightshift/history" "$windows/.nightshift/history"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  # And both retired the named record while leaving the other alone.
  [ ! -f "$windows/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ -f "$windows/.nightshift/receipts/baseline.md" ]
}

@test "Windows refuses to retire before the shift ends, and a name it did not file" {
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  p="$BATS_TEST_TMPDIR/win-retire"
  mkdir -p "$p/.nightshift/receipts"
  cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json"
  printf 'item\n' >"$p/.nightshift/receipts/an-item.md"

  run pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-09-05 -Retire an-item.md
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'before the shift has ended'
  [ -f "$p/.nightshift/receipts/an-item.md" ]

  : >"$p/.nightshift/.ended"
  run pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-09-05 -Retire never-existed.md
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'this run filed no such record'
  [ -f "$p/.nightshift/receipts/an-item.md" ]

  for bad in "../escape.md" "sub/x.md" ".hidden.md"; do
    run pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-09-05 -Retire "$bad"
    [ "$status" -eq 1 ] || { echo "$bad was accepted"; return 1; }
  done
}

# Clock-out archives the live policy, so a later Archive has no policy to read a shift id or an
# archive destination from. These run the whole sequence — gate first, filing afterwards — rather
# than calling the archiver while the policy is still there to answer.

# clock_out <project> — the real gate, on a shift with every box ticked.
clock_out() {
  bind_session "$1"
  jq -nc '{hook_event_name:"Stop",session_id:"test-shift-session",transcript_path:""}' |
    env CLAUDE_PROJECT_DIR="$1" bash "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/run.sh" claude clock-out-gate
}

# composed <project> <shift-id> — a workspace whose shift was composed and is ready to end. The
# list exists before the policy is set, as it does at arming, so the recorded digests are its own.
composed() {
  local sh="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/shift-policy.sh"
  mkdir -p "$1/.nightshift/receipts"
  rm -f "$1/.nightshift/.shift-armed"
  printf '## Items\n- [x] **1. done.**\n' >"$1/.nightshift/punch-list.md"
  jq -nc --arg id "$2" '{schemaVersion:1,shiftId:$id,createdAt:"2026-09-02T00:00:00Z",
    source:"composition",deadlineEpoch:null,verificationLevel:"none",toolingPolicy:"existing-tools"}' |
    "$sh" --project "$1" set --from-json - >/dev/null
  : >"$1/.nightshift/.shift-armed"
}

@test "a shift filed after clock-out is filed under its own name, not a date bucket" {
  p="$(new_project ident-shift-layout)"
  arch_rules "$p" '.archive.layout = "shift" | .archive.root = "history"'
  composed "$p" 9f2c40ab77e51d63
  printf 'a receipt\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"

  run clock_out "$p"
  [ -f "$p/.nightshift/.ended" ]
  # The live policy is gone, exactly as it is for any later Archive.
  [ ! -f "$p/.nightshift/shift-policy.json" ]

  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/history/shift-9f2c40ab77e51d63/receipts/2026-09-05-an-item.md" ] \
    || { echo "filed to: $(find "$p/.nightshift/history" -type d | tr '\n' ' ')"; return 1; }
  [ ! -d "$p/.nightshift/history/2026-09-05" ]
}

@test "an owner edit between clock-out and Archive does not move where the shift files" {
  p="$(new_project ident-frozen-dest)"
  arch_rules "$p" '.archive.layout = "shift" | .archive.root = "history"'
  composed "$p" 9f2c40ab77e51d63
  printf 'a receipt\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  run clock_out "$p"

  # The owner changes their mind after the night is over. The night still files where it decided.
  arch_rules "$p" '.archive.layout = "date" | .archive.root = "elsewhere"'
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/history/shift-9f2c40ab77e51d63/receipts/2026-09-05-an-item.md" ]
  [ ! -d "$p/.nightshift/elsewhere" ]
}

@test "two shifts on one date keep their records apart" {
  p="$(new_project ident-two-shifts)"
  arch_rules "$p" '.archive.layout = "shift" | .archive.root = "history"'

  composed "$p" 1111111111111111
  printf 'the first night\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  run clock_out "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]

  # The same day, a second shift, and a record that happens to share the first one's name.
  rm -f "$p/.nightshift/.ended"
  composed "$p" 2222222222222222
  printf 'the second night\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  run clock_out "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]

  [ "$(cat "$p/.nightshift/history/shift-1111111111111111/receipts/2026-09-05-an-item.md")" = 'the first night' ]
  [ "$(cat "$p/.nightshift/history/shift-2222222222222222/receipts/2026-09-05-an-item.md")" = 'the second night' ]
}

# arch_dir <project> <date> <shift-id> — where that shift is filed.
arch_dir() { bash -c '. "$1"; shift; ns_archive_dir "$@"' _ "$LIB" "$@"; }

@test "each later shift on a date files into its own numbered folder" {
  p="$(new_project same-day-folders)"
  a="$(arch_dir "$p" 2026-09-05 1111111111111111)"
  b="$(arch_dir "$p" 2026-09-05 2222222222222222)"
  c="$(arch_dir "$p" 2026-09-05 3333333333333333)"
  [ "$a" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$b" = "$p/.nightshift/archive/2026-09-05-shift-2" ]
  [ "$c" = "$p/.nightshift/archive/2026-09-05-shift-3" ]
  [ "$(cat "$b/.shift-id")" = 2222222222222222 ]
  # A shift filed again that day comes back to its own folder instead of opening the next one.
  [ "$(arch_dir "$p" 2026-09-05 2222222222222222)" = "$b" ]
  [ "$(arch_dir "$p" 2026-09-05 1111111111111111)" = "$a" ]
  [ ! -e "$p/.nightshift/archive/2026-09-05-shift-4" ]
}

@test "a dated folder that holds records nobody claimed is left alone, and the shift moves on" {
  p="$(new_project same-day-legacy)"
  mkdir -p "$p/.nightshift/archive/2026-09-05"
  printf 'an earlier night\n' >"$p/.nightshift/archive/2026-09-05/shipped.md"
  [ "$(arch_dir "$p" 2026-09-05 1111111111111111)" = "$p/.nightshift/archive/2026-09-05-shift-2" ]
  [ ! -e "$p/.nightshift/archive/2026-09-05/.shift-id" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05-shift-2/.shift-id")" = 1111111111111111 ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05/shipped.md")" = 'an earlier night' ]
}

@test "an empty dated folder nobody claimed is claimed" {
  p="$(new_project same-day-empty)"
  mkdir -p "$p/.nightshift/archive/2026-09-05"
  [ "$(arch_dir "$p" 2026-09-05 1111111111111111)" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05/.shift-id")" = 1111111111111111 ]
}

@test "a shift with no id claims its folder as unknown, and a shift with an id moves past it" {
  p="$(new_project same-day-unknown)"
  [ "$(arch_dir "$p" 2026-09-05 unknown)" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05/.shift-id")" = unknown ]
  printf 'the first night\n' >"$p/.nightshift/archive/2026-09-05/punch-list.md"
  # Filed again, it comes back; the next shift of the day opens its own folder.
  [ "$(arch_dir "$p" 2026-09-05 unknown)" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$(arch_dir "$p" 2026-09-05 '')" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$(arch_dir "$p" 2026-09-05 2222222222222222)" = "$p/.nightshift/archive/2026-09-05-shift-2" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05/.shift-id")" = unknown ]
}

@test "a shift with no id moves past a folder another shift owns" {
  p="$(new_project same-day-unknown-second)"
  [ "$(arch_dir "$p" 2026-09-05 1111111111111111)" = "$p/.nightshift/archive/2026-09-05" ]
  [ "$(arch_dir "$p" 2026-09-05 unknown)" = "$p/.nightshift/archive/2026-09-05-shift-2" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05-shift-2/.shift-id")" = unknown ]
  [ "$(cat "$p/.nightshift/archive/2026-09-05/.shift-id")" = 1111111111111111 ]
}

@test "a second shift's receipt that shares a name with the first one's is filed in its own folder" {
  p="$(new_project same-day-receipts)"
  composed "$p" 1111111111111111
  printf 'the first night\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  run clock_out "$p"
  first="$(ended_folder "$p")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]

  rm -f "$p/.nightshift/.ended"
  composed "$p" 2222222222222222
  printf 'the second night\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  run clock_out "$p"
  second="$(ended_folder "$p")"
  [ "$second" = "$first-shift-2" ]
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]
  [[ "$output" == *"/archive/$second"* ]] || false

  [ "$(cat "$p/.nightshift/archive/$first/receipts/2026-09-05-an-item.md")" = 'the first night' ]
  [ "$(cat "$p/.nightshift/archive/$second/receipts/2026-09-05-an-item.md")" = 'the second night' ]
  [ ! -e "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
}

PUNCH_BODY='# Punch list

## Shift

The contract.

## Gates

- run checks

## Items

- [x] **1. done.**
  - its bullet

- [ ] **2. open.**
'

# ended_with <project> <shift-id> <items-list> — a shift stopped with that punch list.
# ended_folder <project> — the archive folder clock-out claimed for the shift that ended.
ended_folder() { sed -n 's/^archiveFolder=//p' "$1/.nightshift/.ended"; }

ended_with() {
  composed "$1" "$2"
  printf '%s' "$3" >"$1/.nightshift/punch-list.md"
  printf 'owner said stop\n' >"$1/.nightshift/STOP"
  run clock_out "$1"
  rm -f "$1/.nightshift/STOP"
  [ -f "$1/.nightshift/.ended" ]
}

@test "an ended shift's contract and ticked items are filed, and only its contract and open items stay live" {
  p="$(new_project punch-filed)"
  ended_with "$p" 9f2c40ab77e51d63 "$PUNCH_BODY"
  d="$(ended_folder "$p")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  f="$p/.nightshift/archive/$d/punch-list.md"
  [[ "$output" == *"filed the punch list as "*"/archive/$d/punch-list.md"* ]] || false
  # The contract, the gates and the ticked item; the open item is not filed.
  [ "$(cat "$f")" = "$(printf '# Punch list\n\n## Shift\n\nThe contract.\n\n## Gates\n\n- run checks\n\n## Items\n\n- [x] **1. done.**\n  - its bullet')" ]
  [ "$(cat "$p/.nightshift/punch-list.md")" = "$(printf '# Punch list\n\n## Shift\n\nThe contract.\n\n## Gates\n\n- run checks\n\n## Items\n\n- [ ] **2. open.**')" ]
}

@test "an item ticked after the shift was filed joins that shift's filed list once, with its receipt" {
  p="$(new_project punch-later)"
  ended_with "$p" 9f2c40ab77e51d63 '## Items
- [x] **1. done.**
- [ ] **2. open.**
- [ ] **3. open too.**
'
  d="$p/.nightshift/archive/$(ended_folder "$p")"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf '# 2. open.\n\nHalf way.\n' >"$r/2-open.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ "$(grep -c '^- \[' "$d/punch-list.md")" -eq 1 ]
  [ ! -e "$d/receipts/2-open.md" ]

  # Item 2 is finished later: its tick and its receipt are filed into the same shift, once.
  sed -i.bak 's/^- \[ \] \*\*2\. open\.\*\*$/- [x] **2. open.**/' "$p/.nightshift/punch-list.md"
  rm -f "$p/.nightshift/punch-list.md.bak"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ "$(grep '^- \[' "$d/punch-list.md")" = "$(printf '%s\n' '- [x] **1. done.**' '- [x] **2. open.**')" ]
  [ -f "$d/receipts/2-open.md" ]
  [ ! -e "$r/2-open.md" ]
  [ "$(grep '^- \[' "$p/.nightshift/punch-list.md")" = '- [ ] **3. open too.**' ]
  before="$(cksum <"$d/punch-list.md")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ "$(cksum <"$d/punch-list.md")" = "$before" ]
}

@test "a second shift the same day files its own punch list in its own folder" {
  p="$(new_project punch-two)"
  ended_with "$p" 1111111111111111 '## Items
- [x] **1. first night.**
'
  first="$(ended_folder "$p")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  rm -f "$p/.nightshift/.ended"
  ended_with "$p" 2222222222222222 '## Items
- [x] **1. second night.**
'
  second="$(ended_folder "$p")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ "$second" = "$first-shift-2" ]
  grep -qF 'first night' "$p/.nightshift/archive/$first/punch-list.md"
  ! grep -qF 'second night' "$p/.nightshift/archive/$first/punch-list.md" || false
  grep -qF 'second night' "$p/.nightshift/archive/$second/punch-list.md"
  [ "$(cat "$p/.nightshift/archive/$second/.shift-id")" = 2222222222222222 ]
}

@test "a list with only open items files nothing and stays live, and an armed shift's list is never touched" {
  p="$(new_project punch-none)"
  ended_with "$p" 9f2c40ab77e51d63 '## Items
- [ ] **1. open.**
'
  d="$(ended_folder "$p")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ ! -e "$p/.nightshift/archive/$d/punch-list.md" ]
  [ "$(cat "$p/.nightshift/punch-list.md")" = "$(printf '## Items\n- [ ] **1. open.**')" ]

  q="$(new_project punch-armed)"
  composed "$q" 9f2c40ab77e51d63
  : >"$q/.nightshift/.shift-armed"
  before="$(cksum <"$q/.nightshift/punch-list.md")"
  run bash "$ARCHIVE_SH" --project "$q" --date 2026-09-05
  [ ! -e "$q/.nightshift/archive/2026-09-05/punch-list.md" ]
  [ "$(cksum <"$q/.nightshift/punch-list.md")" = "$before" ]
}

@test "a different punch list already filed for the shift is refused and the live list is kept" {
  p="$(new_project punch-clash)"
  ended_with "$p" 9f2c40ab77e51d63 "$PUNCH_BODY"
  d="$p/.nightshift/archive/$(ended_folder "$p")"
  [ "$(cat "$d/.shift-id")" = 9f2c40ab77e51d63 ]
  printf 'an earlier record\n' >"$d/punch-list.md"
  before="$(cksum <"$p/.nightshift/punch-list.md")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [[ "$output" == *'a different punch list is already filed at'* ]] || false
  [ "$(cat "$d/punch-list.md")" = 'an earlier record' ]
  [ "$(cksum <"$p/.nightshift/punch-list.md")" = "$before" ]
}

@test "an unfinished item keeps its evidence through the whole sequence" {
  p="$(new_project ident-open-work)"
  arch_rules "$p" '.archive.layout = "shift" | .archive.root = "history"'
  composed "$p" 9f2c40ab77e51d63
  printf 'the P02 baseline\n' >"$p/.nightshift/receipts/baseline.md"
  printf 'morning\n' >"$p/.nightshift/receipts/morning-2026-09-05-abc.md"
  # The shift is stopped with work still open, which is what STOP and the deadline both do.
  printf '## Items\n- [x] **1. done.**\n- [ ] **2. open, and it needs receipts/baseline.md.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf 'owner said stop\n' >"$p/.nightshift/STOP"
  run clock_out "$p"
  [ -f "$p/.nightshift/.ended" ]

  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire morning-2026-09-05-abc.md
  [ "$status" -eq 0 ]
  # The closed record is retired; the one the open item needs is exactly where it was.
  [ ! -f "$p/.nightshift/receipts/morning-2026-09-05-abc.md" ]
  [ "$(cat "$p/.nightshift/receipts/baseline.md")" = 'the P02 baseline' ]
  [ -f "$p/.nightshift/history/shift-9f2c40ab77e51d63/receipts/baseline.md" ]
}

@test "a different record under a filed name is never overwritten and never removed" {
  p="$(new_project rot-clash)"
  mkdir -p "$p/.nightshift/receipts" "$p/.nightshift/archive/2026-09-05/receipts"
  printf 'live\n' >"$p/.nightshift/receipts/2026-09-05-same.md"
  printf 'unknown\n' >"$p/.nightshift/archive/2026-09-05/.shift-id"
  printf 'already filed\n' >"$p/.nightshift/archive/2026-09-05/receipts/2026-09-05-same.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'a different record is already filed under that name'
  [ "$(cat "$p/.nightshift/archive/2026-09-05/receipts/2026-09-05-same.md")" = 'already filed' ]
  [ "$(cat "$p/.nightshift/receipts/2026-09-05-same.md")" = live ]
}

@test "filing a closed shift twice is safe" {
  p="$(new_project rot-repeat)"
  mkdir -p "$p/.nightshift/receipts"
  printf 'item\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]
  [ ! -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
  before="$(cksum <"$p/.nightshift/archive/2026-09-05/receipts/2026-09-05-an-item.md")"
  # Nothing left to file, and the archived record is untouched.
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05 --retire 2026-09-05-an-item.md
  [ "$status" -eq 0 ]
  [ "$(cksum <"$p/.nightshift/archive/2026-09-05/receipts/2026-09-05-an-item.md")" = "$before" ]
}

@test "a record whose archived copy does not match is kept live" {
  p="$(new_project rot-mismatch)"
  mkdir -p "$p/.nightshift/receipts" "$p/.nightshift/archive/2026-09-05/receipts"
  printf 'the real record\n' >"$p/.nightshift/receipts/2026-09-05-an-item.md"
  # A copy that was truncated by an interrupted earlier run.
  printf 'the real\n' >"$p/.nightshift/archive/2026-09-05/receipts/2026-09-05-an-item.md"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-05
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/receipts/2026-09-05-an-item.md" ]
  [ "$(cat "$p/.nightshift/receipts/2026-09-05-an-item.md")" = 'the real record' ]
}

review_ended() { # <project> <shift-id> <layout>
  printf 'shiftId=%s\narchiveRoot=archive\narchiveLayout=%s\n' "$2" "$3" >"$1/.nightshift/.ended"
}

@test "archive files the snag log's handled entries, keeps only its open entries live, and writes one pointer" {
  p="$(new_project review-snag-only)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '# Snag Log\n\n- leak · tests/x.bats · fixed · 2026-09-09\n- still open · looking\n' \
    >"$p/.nightshift/snag-log.md"
  printf '# Parking Lot\n\n- wait for the owner\n' >"$p/.nightshift/parking-lot.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  # Filed where it sits live: its heading and the handled entry, never the open one.
  dest="$p/.nightshift/archive/2026-09-09/snag-log.md"
  [ "$(cat "$dest")" = "$(printf '# Snag Log\n\n- leak · tests/x.bats · fixed · 2026-09-09')" ]
  # The parking lot has nothing handled: it files nothing and gets no pointer.
  [ ! -e "$p/.nightshift/archive/2026-09-09/parking-lot.md" ]
  grep -qF 'Filed: [2026-09-09](archive/2026-09-09/snag-log.md)' \
    "$p/.nightshift/snag-log.md"
  grep -qF 'still open · looking' "$p/.nightshift/snag-log.md"
  ! grep -qF 'leak ·' "$p/.nightshift/snag-log.md" || false
  ! grep -qF 'Filed:' "$p/.nightshift/parking-lot.md" || false
}

@test "archive files a handled snag whose disposition wrapped" {
  p="$(new_project review-snag-wrap)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '%s\n' \
    '# Snag Log' \
    '' \
    '- leak · tests/x.bats' \
    '  · fixed — join must see the disposition' \
    '  · 2026-09-13' \
    '- still open · looking' \
    >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-13
  [ "$status" -eq 0 ]
  dest="$p/.nightshift/archive/2026-09-13/snag-log.md"
  [ -f "$dest" ]
  grep -qF 'leak · tests/x.bats' "$dest"
  grep -qF 'fixed — join must see the disposition' "$dest"
  grep -qF 'still open · looking' "$p/.nightshift/snag-log.md"
  ! grep -qF 'leak ·' "$p/.nightshift/snag-log.md" || false
}

# One parking lot that crosses every entry boundary: a bullet with an unindented Default line and
# an indented Rollback after a blank line, a heading straight after a bullet, and a paragraph after
# a blank line that carries a disposition of its own.
inbox_bounds() { # <file>
  printf '%s\n' \
    '# Parking Lot' \
    '' \
    '---' \
    '' \
    '- Ship the flag on? · answered: yes, behind the setting' \
    '- **Default:** kept off' \
    '' \
    '  - Rollback: turn it off again' \
    '## Tomorrow' \
    '- Rename the flag? · answered: keep the name' \
    '' \
    'A note the owner wrote as a paragraph · answered: later' \
    '- still open' \
    >"$1"
}

@test "an entry ends where the morning receipt ends it, so a heading or paragraph never leaves with it" {
  p="$(new_project review-bounds)"
  review_ended "$p" aaaa1111bbbb2222 date
  lot="$p/.nightshift/parking-lot.md"
  inbox_bounds "$lot"
  inbox_bounds "$BATS_TEST_TMPDIR/as-it-stood.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-24
  [ "$status" -eq 0 ]
  # Only the answered entries are filed, each whole, under the file's heading; they leave the live one.
  [ "$(cat "$p/.nightshift/archive/2026-09-24/parking-lot.md")" = "$(printf '%s\n' \
    '# Parking Lot' '' '---' '' \
    '- Ship the flag on? · answered: yes, behind the setting' '- **Default:** kept off' '' \
    '  - Rollback: turn it off again' '- Rename the flag? · answered: keep the name')" ]
  grep -qxF '## Tomorrow' "$lot"
  grep -qxF 'A note the owner wrote as a paragraph · answered: later' "$lot"
  grep -qxF -- '- still open' "$lot"
  ! grep -qF 'Ship the flag' "$lot" || false
  ! grep -qF 'kept off' "$lot" || false
  ! grep -qF 'Rename the flag' "$lot" || false
}

@test "both runtimes split an inbox file into the same entries when pwsh is present" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh not installed'
  lot="$BATS_TEST_TMPDIR/bounds.md"
  inbox_bounds "$lot"
  printf '%s\n' '' '- a snag · tests/x.bats' '  · fixed in abc1234 · 2026-09-24' '' \
    'Written as a paragraph' '  and wrapped' '(empty)' '1. numbered, not a bullet' >>"$lot"
  posix="$(bash -c '. "$1"; filed="$(mktemp)"; awk -v op=file -v filed="$filed" \
    -v dispositions="$NS_REVIEW_DISPOSITIONS" -f "$_NS_INBOX_AWK" "$2"; printf "%s\n" "--- filed"; \
    cat "$filed"; printf "%s\n" "--- strays"; ns_inbox_strays "$2"; rm -f "$filed"' _ "$LIB" "$lot")"
  cat >"$BATS_TEST_TMPDIR/split.ps1" <<'PS'
param([string]$Module, [string]$Path)
Import-Module $Module -Force -DisableNameChecking
$keep = New-Object Collections.Generic.List[string]
$filed = New-Object Collections.Generic.List[string]
foreach ($block in (Get-NSInboxBlocks ([IO.File]::ReadAllLines($Path)))) {
  if ($block.Kind -ceq 'entry' -and (Test-NSReviewHandled ($block.Lines -join "`n"))) { $filed.AddRange($block.Lines) }
  else { $keep.AddRange($block.Lines) }
}
$out = New-Object Collections.Generic.List[string]
$out.AddRange($keep); $out.Add('--- filed'); $out.AddRange($filed); $out.Add('--- strays')
foreach ($stray in (Get-NSInboxStrays $Path)) { $out.Add([string]$stray.Line + "`t" + $stray.Text) }
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
[Console]::Out.Write(($out -join "`n") + "`n")
PS
  windows="$(pwsh -NoProfile -NonInteractive -File "$BATS_TEST_TMPDIR/split.ps1" \
    -Module "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1" -Path "$lot")"
  [ "$posix" = "$windows" ]
  printf '%s\n' "$posix" | grep -qxF "$(printf '12\tA note the owner wrote as a paragraph · answered: later')"
  printf '%s\n' "$posix" | grep -qxF "$(printf '18\tWritten as a paragraph')"
  printf '%s\n' "$posix" | grep -qxF "$(printf '21\t1. numbered, not a bullet')"
  [ "$(printf '%s\n' "$posix" | sed -n '/^--- strays$/,$p' | grep -c .)" -eq 4 ]
}

@test "an inbox with only open entries files nothing and gets no pointer, and one with none files nothing" {
  p="$(new_project review-noop)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '# Snag Log\n\n- still open · looking\n' >"$p/.nightshift/snag-log.md"
  printf '# Parking Lot\n\n---\n\n(empty)\n' >"$p/.nightshift/parking-lot.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  [ ! -e "$p/.nightshift/archive/2026-09-09/snag-log.md" ]
  grep -qxF -- '- still open · looking' "$p/.nightshift/snag-log.md"
  ! grep -qF 'Filed:' "$p/.nightshift/snag-log.md" || false
  [ ! -e "$p/.nightshift/archive/2026-09-09/parking-lot.md" ]
}

@test "an entry answered after the shift was filed joins that shift's filed copy once" {
  p="$(new_project review-later)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '%s\n' '# Parking Lot' '' '---' '' \
    '- Q1 · answered: yes' '- Q2 · answered: no' '- Q3 [snags](snag-log.md) · answered: later' \
    '- Q4 still open' '- Q5 [snags](snag-log.md)' >"$p/.nightshift/parking-lot.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-28
  [ "$status" -eq 0 ]
  dest="$p/.nightshift/archive/2026-09-28/parking-lot.md"
  live="$p/.nightshift/parking-lot.md"
  # The three answered entries are filed with their links repointed; the two open ones stay live only.
  [ "$(cat "$dest")" = "$(printf '%s\n' '# Parking Lot' '' '---' '' \
    '- Q1 · answered: yes' '- Q2 · answered: no' '- Q3 [snags](../../snag-log.md) · answered: later')" ]
  ! grep -qF 'Q4' "$dest" || false
  grep -qxF -- '- Q4 still open' "$live"
  grep -qxF -- '- Q5 [snags](snag-log.md)' "$live"
  [ "$(find "$p/.nightshift/archive" -name '*.original.md' | wc -l | tr -d ' ')" -eq 0 ]

  # Q4 is answered afterwards: it joins the same filed copy and leaves the live file.
  sed -i.bak 's/^- Q4 still open$/- Q4 still open · answered: rename it/' "$live" && rm -f "$live.bak"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-28
  [ "$status" -eq 0 ]
  [ "$(tail -n 1 "$dest")" = '- Q4 still open · answered: rename it' ]
  [ "$(grep -c '^- Q' "$dest")" -eq 4 ]
  ! grep -qF 'Q4' "$live" || false
  grep -qxF -- '- Q5 [snags](snag-log.md)' "$live"
  [ "$(grep -c '^Filed:' "$live")" -eq 1 ]

  # Nothing new: a further run changes neither side.
  before="$(cksum <"$dest") $(cksum <"$live")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-28
  [ "$status" -eq 0 ]
  [ "$(cksum <"$dest") $(cksum <"$live")" = "$before" ]
}

@test "a second archive run does not duplicate the pointer or the filed entry" {
  p="$(new_project review-retry)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '# Snag Log\n\n- leak · tests/x.bats · fixed · 2026-09-09\n' >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  dest="$p/.nightshift/archive/2026-09-09/snag-log.md"
  before="$(cksum <"$dest")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  [ "$(cksum <"$dest")" = "$before" ]
  [ "$(grep -c '^Filed:' "$p/.nightshift/snag-log.md")" -eq 1 ]
}

@test "a custom archive.root is the pointer destination" {
  p="$(new_project review-root)"
  jq '.archive.root = "history"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  printf 'shiftId=aaaa1111bbbb2222\narchiveRoot=history\narchiveLayout=date\n' \
    >"$p/.nightshift/.ended"
  printf '# Parking Lot\n\n- ship it · answered · 2026-09-09\n' >"$p/.nightshift/parking-lot.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/history/2026-09-09/parking-lot.md" ]
  grep -qF 'Filed: [2026-09-09](history/2026-09-09/parking-lot.md)' \
    "$p/.nightshift/parking-lot.md"
}

@test "shift layout names the pointer with the shift id" {
  p="$(new_project review-shift)"
  jq '.archive.layout = "shift"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  review_ended "$p" aaaa1111bbbb2222 shift
  printf '# Snag Log\n\n- leak · tests/x.bats · fixed · 2026-09-09\n' >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/archive/shift-aaaa1111bbbb2222/snag-log.md" ]
  grep -qF 'Filed: [aaaa1111bbbb2222](archive/shift-aaaa1111bbbb2222/snag-log.md)' \
    "$p/.nightshift/snag-log.md"
}

@test "two shifts on one date keep distinct destinations" {
  p="$(new_project review-two)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '# Snag Log\n\n- first · x · fixed · 2026-09-09\n' >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  review_ended "$p" cccc3333dddd4444 date
  printf '# Snag Log\n\n- second · y · answered · 2026-09-09\n\nFiled: [2026-09-09](archive/2026-09-09/snag-log.md)\n' \
    >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  grep -qF 'first · x · fixed' "$p/.nightshift/archive/2026-09-09/snag-log.md"
  # The second shift of the day files into its own dated folder, and its pointer says which.
  grep -qF 'second · y · answered' "$p/.nightshift/archive/2026-09-09-shift-2/snag-log.md"
  ! grep -qF 'second' "$p/.nightshift/archive/2026-09-09/snag-log.md" || false
  [ "$(grep -c '^Filed:' "$p/.nightshift/snag-log.md")" -eq 2 ]
  grep -qF 'Filed: [2026-09-09-shift-2](archive/2026-09-09-shift-2/snag-log.md)' \
    "$p/.nightshift/snag-log.md"
  # Each folder holds its own shift's handled entries and nothing else: no pointer is filed.
  [ "$(cat "$p/.nightshift/archive/2026-09-09-shift-2/snag-log.md")" = "$(printf '# Snag Log\n\n- second · y · answered · 2026-09-09')" ]
}

@test "archive files snag and parking-lot entries whose disposition starts the next wrapped line" {
  p="$(new_project review-break-wrap)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '%s\n' \
    '# Snag Log' \
    '' \
    '- leak · found reading tests/x.bats ·' \
    '  fixed in abc123 · 2026-09-13' \
    '- still open · looking' \
    >"$p/.nightshift/snag-log.md"
  printf '%s\n' \
    '# Parking Lot' \
    '' \
    '- Which port? · default 8080 · it is free ·' \
    '  answered by owner: keep 8080' \
    >"$p/.nightshift/parking-lot.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-13
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  grep -qF 'fixed in abc123' "$p/.nightshift/archive/2026-09-13/snag-log.md"
  ! grep -qF 'leak ·' "$p/.nightshift/snag-log.md" || false
  grep -qF 'still open · looking' "$p/.nightshift/snag-log.md"
  grep -qF 'answered by owner: keep 8080' "$p/.nightshift/archive/2026-09-13/parking-lot.md"
  ! grep -qF 'Which port?' "$p/.nightshift/parking-lot.md" || false
}

@test "a broken Filed pointer is reported in the snag log" {
  p="$(new_project review-broken)"
  review_ended "$p" aaaa1111bbbb2222 date
  printf '# Snag Log\n\nFiled: [2026-09-09](archive/missing/snag-log.md)\n' \
    >"$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  grep -qF 'broken archive pointer · archive/missing/snag-log.md is not a readable file' \
    "$p/.nightshift/snag-log.md"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  [ "$(grep -c 'broken archive pointer' "$p/.nightshift/snag-log.md")" -eq 1 ]
}

@test "the archived index lists receipts in item order, not text order" {
  d="$BATS_TEST_TMPDIR/archive-order/receipts"
  mkdir -p "$d"
  for label in "1. One." "2. Two." "10. Ten." "A1 Alpha one." "A2 Alpha two." "A10 Alpha ten." "B1 Beta one."; do
    f="$(bash -c '. "$1"; ns_receipt_basename "$2"' _ "$LIB" "$label").md"
    printf '# %s\n\nDone.\n' "$label" >"$d/$f"
  done
  printf '# Unnumbered.\n\nDone.\n' >"$d/unnumbered.md"
  bash -c '. "$1"; ns_receipts_write_archive_index "$2" 2026-09-05' _ "$LIB" "$d"
  run sed -n 's/^| \([^|]*\) | ticked |.*/\1/p' "$d/README.md"
  [ "$status" -eq 0 ]
  [ "$output" = "$(printf '%s\n' '1. One.' '2. Two.' '10. Ten.' 'A1 Alpha one.' 'A2 Alpha two.' \
    'A10 Alpha ten.' 'B1 Beta one.' 'Unnumbered.')" ]
}

# current_site <project> — a workspace in the current layout whose shift has just ended: the review
# files in inbox/, the runtime's records in run/, and the folder clock-out claimed on record.
current_site() {
  local p="$1" n="$1/.nightshift"
  rm -f "$n/.shift-armed"
  printf '2\n' >"$n/state-version"
  mkdir -p "$n/receipts" "$n/inbox" "$n/run/usage" "$n/staging"
  printf '# Punch List — Archive follow-ups\n\n> contract\n\n## Items\n\n- [x] **1. Done.** <!-- id: ab12 -->\n  - Verify: x\n- [ ] **2. Open.** <!-- id: cd34 -->\n' \
    >"$n/punch-list.md"
  printf '# 1. Done.\n\nSee [snags](../inbox/snag-log.md) and [drafts](../staging/drafting-table.md).\n' \
    >"$n/receipts/01-done-ab12.md"
  printf '# 2. Open.\n\nhalf way\n' >"$n/receipts/02-open-cd34.md"
  printf '# Snag Log\n\n---\n\n- a bug · evidence · fixed in abc · 2026-09-25\n- an open one · evidence · 2026-09-25\n' \
    >"$n/inbox/snag-log.md"
  printf '# Parking Lot\n\n---\n\n- a question · default · answered: yes · 2026-09-25\n' >"$n/inbox/parking-lot.md"
  printf '# Drafting Table\n' >"$n/staging/drafting-table.md"
  printf '# Shift Log\n2026-09-25 a line\n' >"$n/run/shift-log.md"
  printf 'arm\tP01\n' >"$n/run/usage/marks.tsv"
  bash -c '. "$1"; . "$2"; ns_gate_record_ending "$3" "$4" 1111222233334444' _ "$LIB" \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh" "$n" "$p"
}

@test "an ended shift is filed into its own folder laid out like the live site" {
  p="$(new_project mirror)"
  current_site "$p"
  n="$p/.nightshift"
  d="$n/archive/$(sed -n 's/^archiveFolder=//p' "$n/run/.ended")"
  grep -qxF 'shiftName=Archive follow-ups' "$n/run/.ended"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(cd -P "${lines[0]}" && pwd)" = "$(cd -P "$d" && pwd)" ]
  # Every record at the path it has live.
  # Only what is closed, once: no open item's receipt and no second copy of any page.
  [ "$(cd "$d" && find . -type f | LC_ALL=C sort | paste -sd' ' -)" = \
    './.shift-id ./inbox/parking-lot.md ./inbox/snag-log.md ./punch-list.md ./receipts/01-done-ab12.md ./receipts/README.md ./run/shift-log.md ./run/usage/marks.tsv' ]
  ! grep -qF 'an open one' "$d/inbox/snag-log.md" || false
  ! grep -qF '2. Open.' "$d/punch-list.md" || false
  grep -qF '1. Done.' "$d/punch-list.md"
  grep -qxF '2026-09-25 a line' "$d/run/shift-log.md"
  # A link to a filed record reads as written; one to a record that stayed live reaches back to it.
  grep -qF '[snags](../inbox/snag-log.md)' "$d/receipts/01-done-ab12.md"
  grep -qF '[drafts](../../../staging/drafting-table.md)' "$d/receipts/01-done-ab12.md"
  ( cd "$d/receipts" && [ -f ../inbox/snag-log.md ] && [ -f ../../../staging/drafting-table.md ] )
  # Live keeps only what is open.
  [ "$(cd "$n/receipts" && ls | LC_ALL=C sort | paste -sd' ' -)" = '02-open-cd34.md README.md' ]
  [ "$(grep -c '^- ' "$n/inbox/snag-log.md")" -eq 1 ]
  grep -qxF "Filed: [${d##*/}](../archive/${d##*/}/inbox/snag-log.md)" "$n/inbox/snag-log.md"
  ! grep -qF 'a question' "$n/inbox/parking-lot.md" || false
  ! grep -qF '1. Done.' "$n/punch-list.md" || false
  grep -qF '2. Open.' "$n/punch-list.md"
  [ "$(cat "$n/run/shift-log.md")" = '# Shift Log' ]
  [ ! -e "$n/run/usage" ]
}

@test "filing a shift again changes nothing and never repoints a link twice" {
  p="$(new_project mirror-twice)"
  current_site "$p"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  d="${lines[0]}"
  before="$(cd "$d" && find . -type f -exec cksum {} + | LC_ALL=C sort)"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(cd "$d" && find . -type f -exec cksum {} + | LC_ALL=C sort)" = "$before" ]
  if printf '%s\n' "$output" | grep -qF 'kept in live storage'; then echo "$output"; return 1; fi
}

@test "a later Archive of an ended shift returns to the folder clock-out claimed, whatever the date" {
  p="$(new_project mirror-later)"
  current_site "$p"
  n="$p/.nightshift"
  claimed="$(sed -n 's/^archiveFolder=//p' "$n/run/.ended")"
  run bash "$ARCHIVE_SH" --project "$p" --date 2031-01-01
  [ "$status" -eq 0 ]
  [ "$(cd -P "${lines[0]}" && pwd)" = "$(cd -P "$n/archive/$claimed" && pwd)" ]
  [ ! -e "$n/archive/2031-01-01" ]
}

@test "a named shift files under its name in the name and date-name layouts, and a second one takes -shift-2" {
  for layout in name date-name; do
    p="$(new_project "named-$layout")"
    arch_rules "$p" ".archive.layout = \"$layout\""
    current_site "$p"
    first="$(sed -n 's/^archiveFolder=//p' "$p/.nightshift/run/.ended")"
    case "$layout" in
      name) [ "$first" = archive-follow-ups ] ;;
      *) [ "$first" = "$(date +%Y-%m-%d)-archive-follow-ups" ] ;;
    esac
    bash -c '. "$1"; . "$2"; ns_gate_record_ending "$3" "$4" 5555666677778888' _ "$LIB" \
      "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh" "$p/.nightshift" "$p"
    [ "$(sed -n 's/^archiveFolder=//p' "$p/.nightshift/run/.ended")" = "$first-shift-2" ]
  done
  # A shift with no name files by date under either layout.
  p="$(new_project named-none)"
  arch_rules "$p" '.archive.layout = "date-name"'
  current_site "$p"
  printf '# Punch List\n\n## Items\n' >"$p/.nightshift/punch-list.md"
  bash -c '. "$1"; . "$2"; ns_gate_record_ending "$3" "$4" 9999000011112222' _ "$LIB" \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh" "$p/.nightshift" "$p"
  [ "$(sed -n 's/^archiveFolder=//p' "$p/.nightshift/run/.ended")" = "$(date +%Y-%m-%d)" ]
  grep -qxF 'shiftName=' "$p/.nightshift/run/.ended"
}

@test "a usage folder a Start set aside goes to the folder of the shift it belongs to" {
  p="$(new_project mirror-usage)"
  current_site "$p"
  n="$p/.nightshift"
  mkdir -p "$n/archive/2026-09-20" "$n/run/usage-4444555566667777" "$n/run/usage-unknown"
  printf '4444555566667777\n' >"$n/archive/2026-09-20/.shift-id"
  printf 'theirs\n' >"$n/run/usage-4444555566667777/marks.tsv"
  printf 'nobody knows\n' >"$n/run/usage-unknown/marks.tsv"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  d="${lines[0]}"
  [ "$(cat "$n/archive/2026-09-20/run/usage/marks.tsv")" = theirs ]
  [ "$(cat "$d/run/usage-unknown/marks.tsv")" = 'nobody knows' ]
  [ ! -e "$n/run/usage-4444555566667777" ] && [ ! -e "$n/run/usage-unknown" ]
}

@test "the ended shift's policy still live is filed, and the next shift's is left where it is" {
  p="$(new_project mirror-policy)"
  current_site "$p"
  n="$p/.nightshift"
  printf '{"schemaVersion":1,"shiftId":"1111222233334444","createdAt":"2026-09-25T00:00:00Z","source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools"}\n' \
    >"$n/run/shift-policy.json"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  d="${lines[0]}"
  jq -e '.shiftId == "1111222233334444"' "$d/run/shift-policy.json" >/dev/null
  [ ! -e "$n/run/shift-policy.json" ]

  q="$(new_project mirror-next)"
  current_site "$q"
  printf '{"schemaVersion":1,"shiftId":"aaaabbbbccccdddd","createdAt":"2026-09-26T00:00:00Z","source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools"}\n' \
    >"$q/.nightshift/run/shift-policy.json"
  run bash "$ARCHIVE_SH" --project "$q"
  [ "$status" -eq 0 ]
  jq -e '.shiftId == "aaaabbbbccccdddd"' "$q/.nightshift/run/shift-policy.json" >/dev/null
  [ "$(cat "${lines[0]}/.shift-id")" = 1111222233334444 ]
  [ ! -e "${lines[0]}/run/shift-policy.json" ]
}

@test "archive anchors a bare run/ ignore so filed run records reach the receipts repository" {
  p="$(new_project anchor-run)"
  current_site "$p"
  n="$p/.nightshift"
  d="archive/$(sed -n 's/^archiveFolder=//p' "$n/run/.ended")"
  git -C "$n" init -q
  printf 'STOP\nrun/\n' >"$n/.gitignore"
  run bash "$ARCHIVE_SH" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(cat "$n/.gitignore")" = "$(printf 'STOP\n/run/')" ]
  git -C "$n" check-ignore -q run/shift-log.md
  ! git -C "$n" check-ignore -q "$d/run/shift-log.md" || false

  q="$(new_project anchor-dedupe)"
  current_site "$q"
  printf 'run/\n/run/\nSTOP\n' >"$q/.nightshift/.gitignore"
  run bash "$ARCHIVE_SH" --project "$q"
  [ "$status" -eq 0 ]
  [ "$(cat "$q/.nightshift/.gitignore")" = "$(printf '/run/\nSTOP')" ]
}

@test "a second clock-out of a shift appends its findings to the ones already filed" {
  p="$(new_project mirror-findings)"
  current_site "$p"
  n="$p/.nightshift"
  mkdir -p "$n/run/evidence"
  for record in one two; do
    printf '{"record":"%s"}\n' "$record" >"$n/run/evidence/findings.jsonl"
    run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/evidence-archive.sh" \
      --project "$p" --shift-id 1111222233334444
    [ "$status" -eq 0 ]
  done
  d="$n/archive/$(sed -n 's/^archiveFolder=//p' "$n/run/.ended")"
  [ "$(cat "$d/run/evidence/findings.jsonl")" = "$(printf '{"record":"one"}\n{"record":"two"}')" ]
  [ ! -s "$n/run/evidence/findings.jsonl" ]
}

# two_finished_runs <name> — two runs, each with one ticked item and its receipt.
two_finished_runs() {
  local p r
  p="$(two_runs "$1")"
  for r in a b; do
    mkdir -p "$p/.nightshift/runs/$r/receipts"
    printf '# Punch List — %s\n\n## Contract\n\n- c\n\n## Items\n- [x] **1. %s first.** <!-- id: %s001 -->\n- [ ] **2. %s second.** <!-- id: %s002 -->\n' \
      "$r" "$r" "$r" "$r" "$r" >"$p/.nightshift/runs/$r/punch-list.md"
    printf '# 1. %s first.\n\nDone.\n' "$r" >"$p/.nightshift/runs/$r/receipts/01-$r-first-${r}001.md"
  done
  printf '%s' "$p"
}

@test "archiving one of two runs files only that run's records, on both hosts" {
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_finished_runs "archive-one-$shell")"
    # Run a has ended, so its closed records leave live storage; run b is still armed.
    rm -f "$p/.nightshift/runs/a/run/.shift-armed"
    : >"$p/.nightshift/runs/a/run/.ended"
    b_before="$(cd "$p/.nightshift/runs/b" && find . -type f -exec cksum {} + | sort)"
    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27
      [ "$status" -eq 2 ]
      printf '%s\n' "$output" | grep -qF 'several runs and none named; name one with --run: a b'
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27 --run a
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27
      [ "$status" -eq 2 ]
      printf '%s\n' "$output" | grep -qF 'several runs and none named; name one with --run: a b'
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27 -Run a
    fi
    [ "$status" -eq 0 ]
    [ -f "$p/.nightshift/archive/2026-11-27/runs/a/receipts/01-a-first-a001.md" ]
    [ ! -e "$p/.nightshift/runs/a/receipts/01-a-first-a001.md" ]
    if find "$p/.nightshift/archive" -path '*/runs/b/*' | grep -q .; then return 1; fi
    [ "$(cd "$p/.nightshift/runs/b" && find . -type f -exec cksum {} + | sort)" = "$b_before" ]
  done
}

# A finished run is one that has ended and whose list has no open item and no stopped item.
# Archiving it files the contract with the items, moves the rest of runs/<run>/, and removes the
# folder. Lease and lock files are dropped. Another finished run stays until it is named.
@test "a finished run's folder moves into the archive and its links still resolve, on both hosts" {
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_runs "archive-folder-$shell")"
    n="$p/.nightshift"
    mkdir -p "$n/staging" "$n/runs/a/receipts" "$n/runs/a/inbox" "$n/runs/a/run/.lock.d" \
      "$n/runs/older/receipts" "$n/runs/older/run" "$n/runs/held/run"
    printf '# Drafting table\n\nStill live.\n' >"$n/staging/drafting-table.md"
    printf '# Punch List — a\n\n## Contract\n\nKeep the seam.\n\n## Items\n- [x] **1. a first.** <!-- id: a001 -->\n' \
      >"$n/runs/a/punch-list.md"
    printf '# 1. a first.\n\nThe snag is [here](../inbox/snag-log.md), the notes are [here](../notes.md), and the table is [here](../../../staging/drafting-table.md).\n' \
      >"$n/runs/a/receipts/01-a-first-a001.md"
    printf '# Notes\n\nThe receipt is [here](receipts/01-a-first-a001.md).\n' >"$n/runs/a/notes.md"
    printf '# Snag log\n\n- a seam · tests/archive-receipts.bats · fixed · 2026-11-27\n- the notes are still [here](../notes.md)\n' \
      >"$n/runs/a/inbox/snag-log.md"
    printf '# Parking lot\n\n- whether to keep the name\n' >"$n/runs/a/inbox/parking-lot.md"
    printf '# Shift Log\n\nclocked the seam\n' >"$n/runs/a/run/shift-log.md"
    printf 'STOP\n' >"$n/runs/a/STOP"
    printf 'host=claude\n' >"$n/runs/a/run/worker-result"
    printf 'lease-secret-yg0d\n' >"$n/runs/a/run/.shift-lease"
    printf 'lock-secret-yg0d\n' >"$n/runs/a/run/.lock.d/lock"
    rm -f "$n/runs/a/run/.shift-armed"
    : >"$n/runs/a/run/.ended"

    rm -f "$n/runs/b/run/.shift-armed"
    : >"$n/runs/b/run/.ended"

    printf '# Punch List — older\n\n## Items\n- [x] **1. older note.**\n' >"$n/runs/older/punch-list.md"
    printf 'older note\n' >"$n/runs/older/notes.md"
    rm -f "$n/runs/older/run/.shift-armed"
    : >"$n/runs/older/run/.ended"

    printf '# Punch List — held\n\n## Items\n- [-] **1. held.** <!-- id: h001 -->\n' >"$n/runs/held/punch-list.md"
    printf 'held stays\n' >"$n/runs/held/notes.md"
    rm -f "$n/runs/held/run/.shift-armed"
    : >"$n/runs/held/run/.ended"

    b_before="$(cd "$n/runs/b" && find . -type f -exec cksum {} + | sort)"
    older_before="$(cd "$n/runs/older" && find . -type f -exec cksum {} + | sort)"
    held_before="$(cd "$n/runs/held" && find . -type f -exec cksum {} + | sort)"
    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27 --run a
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27 -Run a
    fi
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    arc="$n/archive/2026-11-27"
    [ ! -e "$n/runs/a" ]
    [ -f "$arc/runs/a/punch-list.md" ]
    grep -qF 'Keep the seam' "$arc/runs/a/punch-list.md"
    grep -qF 'a first' "$arc/runs/a/punch-list.md"
    grep -qF 'clocked the seam' "$arc/runs/a/run/shift-log.md"
    grep -qF 'STOP' "$arc/runs/a/STOP"
    grep -qF 'host=claude' "$arc/runs/a/run/worker-result"
    if grep -R -F 'lease-secret-yg0d' "$arc" >/dev/null; then echo "the lease was archived"; return 1; fi
    if grep -R -F 'lock-secret-yg0d' "$arc" >/dev/null; then echo "the lock was archived"; return 1; fi
    receipt="$arc/runs/a/receipts/01-a-first-a001.md"
    grep -qF '(../inbox/snag-log.md)' "$receipt"
    grep -qF '(../notes.md)' "$receipt"
    grep -qF '(../../../../../staging/drafting-table.md)' "$receipt"
    ( cd "${receipt%/*}" && [ -f ../inbox/snag-log.md ] && [ -f ../notes.md ] && [ -f ../../../../../staging/drafting-table.md ] ) \
      || { echo "a filed link does not resolve"; return 1; }
    grep -qF '(../notes.md)' "$arc/runs/a/inbox/snag-log.md"
    grep -qF 'fixed' "$arc/runs/a/inbox/snag-log.md"
    grep -qF 'whether to keep the name' "$arc/runs/a/inbox/parking-lot.md"
    ( cd "$arc/runs/a/inbox" && [ -f ../notes.md ] ) || { echo "the open snag no longer reaches the notes"; return 1; }
    grep -qF '(receipts/01-a-first-a001.md)' "$arc/runs/a/notes.md"
    ( cd "$arc/runs/a" && [ -f receipts/01-a-first-a001.md ] ) || { echo "the notes no longer reach the receipt"; return 1; }
    [ "$(cd "$n/runs/b" && find . -type f -exec cksum {} + | sort)" = "$b_before" ]
    [ "$(cd "$n/runs/older" && find . -type f -exec cksum {} + | sort)" = "$older_before" ]
    [ "$(cd "$n/runs/held" && find . -type f -exec cksum {} + | sort)" = "$held_before" ]
    if find "$arc" -path '*/runs/older/*' -o -path '*/runs/held/*' -o -path '*/runs/b/*' | grep -q .; then
      echo "another run was filed with a"; return 1
    fi

    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27 --run older
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27 -Run older
    fi
    [ "$status" -eq 0 ]
    [ ! -e "$n/runs/older" ]
    [ -f "$arc/runs/older/notes.md" ]
    [ "$(cd "$n/runs/b" && find . -type f -exec cksum {} + | sort)" = "$b_before" ]
    [ "$(cd "$n/runs/held" && find . -type f -exec cksum {} + | sort)" = "$held_before" ]

    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27 --run held
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27 -Run held
    fi
    [ "$status" -eq 0 ]
    [ -f "$n/runs/held/notes.md" ]
    grep -qF '[-]' "$n/runs/held/punch-list.md"
    [ ! -e "$arc/runs/held" ]
  done
}

# A helper folder left beside its shift is moved inside that shift before the shift is filed, so
# the archive holds one folder. A helper already inside the shift stays put, and another shift's
# helper is left alone. Status, stop and receipts already find either place.
@test "filing a shift moves a helper folder from beside it into the shift, on both hosts" {
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_runs "archive-helpers-$shell")"
    n="$p/.nightshift"
    mkdir -p "$n/runs/a-helper-ab12/run" "$n/runs/a/helpers/review-cd34/run" "$n/runs/b-helper-zz99/run" "$n/runs/a/receipts"
    printf 'parent=a\nitem=ab12\n' >"$n/runs/a-helper-ab12/run/helper"
    printf 'legacy helper log\n' >"$n/runs/a-helper-ab12/run/worker-output.log"
    printf 'parent=a\nitem=cd34\nrole=review\n' >"$n/runs/a/helpers/review-cd34/run/helper"
    printf 'nested reviewer log\n' >"$n/runs/a/helpers/review-cd34/run/worker-output.log"
    printf 'parent=b\nitem=zz99\n' >"$n/runs/b-helper-zz99/run/helper"
    printf 'other shift\n' >"$n/runs/b-helper-zz99/run/worker-output.log"
    if [ "$shell" = posix ]; then
      run bash -c '
        . "$1"
        ns="$2"
        legacy="$(NIGHTSHIFT_RUN=a-helper-ab12 ns_layout_path "$ns" worker-output)"
        nested="$(NIGHTSHIFT_RUN=a-review-cd34 ns_layout_path "$ns" worker-output)"
        receipts="$(NIGHTSHIFT_RUN=a-review-cd34 ns_layout_path "$ns" receipts)"
        [ "$legacy" = "$ns/runs/a-helper-ab12/run/worker-output.log" ]
        [ "$nested" = "$ns/runs/a/helpers/review-cd34/run/worker-output.log" ]
        [ "$receipts" = "$ns/runs/a/receipts" ]
        ns_helper_stop "$ns" a-review-cd34 "test over" >/dev/null
        [ -f "$ns/runs/a/helpers/review-cd34/STOP" ]
      ' _ "$LIB" "$n"
      [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/status.sh" --project "$p" --run a
      [ "$status" -eq 0 ]
      printf '%s\n' "$output" | grep -qF 'a-helper-ab12' || { printf '%s\n' "$output"; return 1; }
      printf '%s\n' "$output" | grep -qF 'a-review-cd34' || { printf '%s\n' "$output"; return 1; }
      printf '# Punch List — a\n\n## Items\n- [x] **1. a first.** <!-- id: a001 -->\n' >"$n/runs/a/punch-list.md"
      rm -f "$n/runs/a/run/.shift-armed"
      : >"$n/runs/a/run/.ended"
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-11-27 --run a
    else
      run env NS_MODULE="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1" NS_NS="$n" \
        pwsh -NoProfile -NonInteractive -Command '
        Import-Module $env:NS_MODULE -Force -DisableNameChecking
        $ns = $env:NS_NS
        $env:NIGHTSHIFT_RUN = "a-helper-ab12"
        $legacy = Get-NSLayoutRelativePath $ns "worker-output"
        $env:NIGHTSHIFT_RUN = "a-review-cd34"
        $nested = Get-NSLayoutRelativePath $ns "worker-output"
        $receipts = Get-NSLayoutRelativePath $ns "receipts"
        if ($legacy -cne "runs/a-helper-ab12/run/worker-output.log") { throw "legacy path $legacy" }
        if ($nested -cne "runs/a/helpers/review-cd34/run/worker-output.log") { throw "nested path $nested" }
        if ($receipts -cne "runs/a/receipts") { throw "receipts path $receipts" }
        $null = Stop-NSHelper $ns "a-review-cd34" "test over"
        if (-not (Test-Path -LiteralPath (Join-Path $ns "runs/a/helpers/review-cd34/STOP"))) { throw "stop missed the nested helper" }
      '
      [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/status.ps1" -Project "$p" -Run a
      [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
      printf '%s\n' "$output" | grep -qF 'a-helper-ab12' || { printf '%s\n' "$output"; return 1; }
      printf '%s\n' "$output" | grep -qF 'a-review-cd34' || { printf '%s\n' "$output"; return 1; }
      printf '# Punch List — a\n\n## Items\n- [x] **1. a first.** <!-- id: a001 -->\n' >"$n/runs/a/punch-list.md"
      rm -f "$n/runs/a/run/.shift-armed"
      : >"$n/runs/a/run/.ended"
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/status.ps1" -Project "$p" -Run a
      [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
      printf '%s\n' "$output" | grep -qF 'a-helper-ab12' || { printf '%s\n' "$output"; return 1; }
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-11-27 -Run a
    fi
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    [ ! -e "$n/runs/a" ]
    [ ! -e "$n/runs/a-helper-ab12" ]
    [ -f "$n/archive/2026-11-27/runs/a/helpers/helper-ab12/run/worker-output.log" ]
    grep -qF 'legacy helper log' "$n/archive/2026-11-27/runs/a/helpers/helper-ab12/run/worker-output.log"
    [ -f "$n/archive/2026-11-27/runs/a/helpers/review-cd34/run/worker-output.log" ]
    grep -qF 'nested reviewer log' "$n/archive/2026-11-27/runs/a/helpers/review-cd34/run/worker-output.log"
    [ -f "$n/runs/b-helper-zz99/run/worker-output.log" ]
    grep -qF 'other shift' "$n/runs/b-helper-zz99/run/worker-output.log"
  done
}

@test "filed receipts link the neighbours that were filed, and the open one links what stayed" {
  local p r d morning f1 f2 f3 left right index line
  nav() {
    awk '
      $0 == "<!-- nightshift:nav -->" { show = 1; next }
      $0 == "<!-- /nightshift:nav -->" { exit }
      show { print; exit }
    ' "$1"
  }
  join_nav() {
    local dot sep out part
    dot=$'\xc2\xb7'
    sep=" $dot "
    out="$1"
    shift
    for part in "$@"; do
      out="$out$sep$part"
    done
    printf '%s' "$out"
  }
  p="$(new_project receipts-nav-archive)"
  r="$p/.nightshift/receipts"
  mkdir -p "$r"
  printf 'Date: 2026-09-09\n\n## Items\n- [x] **1. First.**\n- [x] **2. Second.**\n- [ ] **3. Third.**\n' \
    >"$p/.nightshift/punch-list.md"
  printf '# 1. First.\n\nFirst stays.\n' >"$r/1-first.md"
  printf '# 2. Second.\n\nSecond stays.\n' >"$r/2-second.md"
  printf '# 3. Third.\n\nStill going.\n' >"$r/3-third.md"
  morning=morning-2026-09-09-aaa.md
  printf '# Morning\n' >"$r/$morning"
  closed "$p"
  run bash "$ARCHIVE_SH" --project "$p" --date 2026-09-09
  [ "$status" -eq 0 ]
  d="$p/.nightshift/archive/2026-09-09/receipts"
  f1="$d/1-first.md"
  f2="$d/2-second.md"
  f3="$r/3-third.md"
  [ -f "$f1" ] && [ -f "$f2" ] && [ -f "$f3" ]
  [ ! -e "$r/1-first.md" ] && [ ! -e "$r/2-second.md" ] && [ ! -e "$d/3-third.md" ]
  left=$'\xe2\x86\x90'
  right=$'\xe2\x86\x92'
  index='[Index](./README.md)'
  line="$(join_nav "$index" "[next item $right](./2-second.md)" "[Morning page](./$morning)")"
  [ "$(nav "$f1")" = "$line" ]
  ! printf '%s\n' "$(nav "$f1")" | grep -qF "$left" || false
  ! printf '%s\n' "$(nav "$f1")" | grep -qF '3-third.md' || false
  line="$(join_nav "$index" "[$left previous item](./1-first.md)" "[Morning page](./$morning)")"
  [ "$(nav "$f2")" = "$line" ]
  ! printf '%s\n' "$(nav "$f2")" | grep -qF "$right" || false
  ! printf '%s\n' "$(nav "$f2")" | grep -qF '3-third.md' || false
  line="$(join_nav "$index" "[Morning page](./$morning)")"
  [ "$(nav "$f3")" = "$line" ]
  ! printf '%s\n' "$(nav "$f3")" | grep -qF "$left" || false
  ! printf '%s\n' "$(nav "$f3")" | grep -qF '1-first.md' || false
  ! printf '%s\n' "$(nav "$f3")" | grep -qF '2-second.md' || false
  grep -qxF 'First stays.' "$f1"
  grep -qxF 'Second stays.' "$f2"
  grep -qxF 'Still going.' "$f3"
  ( cd "$d" && [ -f README.md ] && [ -f 2-second.md ] && [ -f "$morning" ] )
  ( cd "$r" && [ -f README.md ] && [ -f "$morning" ] && [ -f 3-third.md ] )
}

@test "a finished run whose inbox holds only template text leaves no folder, and one with a paragraph keeps it" {
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_runs "archive-stub-$shell")"
    n="$p/.nightshift"
    for r in a b; do
      mkdir -p "$n/runs/$r/inbox" "$n/runs/$r/receipts"
      printf '# Punch List — %s\n\n## Items\n- [x] **1. done.** <!-- id: %s001 -->\n' "$r" "$r" >"$n/runs/$r/punch-list.md"
      printf '# Snag Log\n\n> Findings ledger. Read this before reporting findings.\n\n**Each entry** is one bullet.\n\n---\n\n- a seam · a test · fixed in ab12 · 2026-12-05\n' \
        >"$n/runs/$r/inbox/snag-log.md"
      printf '# Parking Lot\n\n> Decisions for the owner.\n\n---\n\n(empty)\n' >"$n/runs/$r/inbox/parking-lot.md"
      rm -f "$n/runs/$r/run/.shift-armed"
      : >"$n/runs/$r/run/.ended"
    done
    printf '\nThe owner wrote this paragraph below the rule.\n' >>"$n/runs/b/inbox/snag-log.md"
    for r in a b; do
      if [ "$shell" = posix ]; then
        run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$p" --date 2026-12-05 --run "$r"
      else
        run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-12-05 -Run "$r"
      fi
      [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    done
    [ ! -e "$n/runs/a" ] || { find "$n/runs/a"; return 1; }
    grep -rqF 'a seam' "$n/archive"
    grep -qF 'The owner wrote this paragraph below the rule.' "$n/runs/b/inbox/snag-log.md"
  done
}

# linked_note <repo> <branch> <worktree> <file> — a linked worktree on <branch> with one commit.
linked_note() {
  git -C "$1" worktree add -q -b "$2" "$3"
  printf '%s\n' "$4" >"$3/$4"
  git -C "$3" add "$4"
  git -C "$3" commit -q -m "$4"
}

# worktree_record <file> <path> <branch> <checkout> <shift>
worktree_record() {
  mkdir -p "${1%/*}"
  printf 'path=%s\nbranch=%s\nbase=base\ncheckout=%s\nshift=%s\n' "$2" "$3" "$4" "$5" >"$1"
}

# A finished run's own worktree and each helper's are removed once the branch is in the owner's
# checkout. The branch stays. An unmerged helper stays and is named. Another run's helper is left
# alone. One helper still sits beside the run, so it has to be brought in before its record is read.
@test "archive removes a finished run's merged helper worktrees and names the unmerged one, on both hosts" {
  local shell p root n repo sid trees br_shift br_mrg1 br_mrg2 br_stay br_oth
  local wt_shift wt_mrg1 wt_mrg2 wt_stay wt_oth arc
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_runs "archive-helper-wt-$shell")"
    root="$(cd -P "$p" && pwd)"
    n="$root/.nightshift"
    repo="$root"
    sid=sidwt01
    trees="$n/worktrees"
    mkdir -p "$trees"
    br_shift=shift/trial
    br_mrg1=shift/trial-helper-mrg1
    br_mrg2=shift/trial-helper-mrg2
    br_stay=shift/trial-helper-stay
    br_oth=shift/other-helper-oth1
    wt_shift="$trees/$sid"
    wt_mrg1="$trees/$sid-mrg1"
    wt_mrg2="$trees/$sid-mrg2"
    wt_stay="$trees/$sid-stay"
    wt_oth="$trees/other-oth1"
    linked_note "$repo" "$br_shift" "$wt_shift" shift.txt
    linked_note "$repo" "$br_mrg1" "$wt_mrg1" mrg1.txt
    linked_note "$repo" "$br_mrg2" "$wt_mrg2" mrg2.txt
    linked_note "$repo" "$br_stay" "$wt_stay" stay.txt
    linked_note "$repo" "$br_oth" "$wt_oth" oth.txt
    git -C "$repo" merge -q --no-ff --no-edit "$br_shift"
    git -C "$repo" merge -q --no-ff --no-edit "$br_mrg1"
    git -C "$repo" merge -q --no-ff --no-edit "$br_mrg2"
    worktree_record "$n/runs/a/run/shift-worktree" "$wt_shift" "$br_shift" "$repo" "$sid"
    mkdir -p "$n/runs/a-helper-mrg1/run" "$n/runs/a/helpers/helper-mrg2/run" \
      "$n/runs/a/helpers/helper-stay/run" "$n/runs/b-helper-oth1/run"
    printf 'parent=a\nitem=mrg1\n' >"$n/runs/a-helper-mrg1/run/helper"
    printf 'legacy mrg1\n' >"$n/runs/a-helper-mrg1/run/worker-output.log"
    worktree_record "$n/runs/a-helper-mrg1/run/shift-worktree" "$wt_mrg1" "$br_mrg1" "$repo" "$sid"
    printf 'parent=a\nitem=mrg2\n' >"$n/runs/a/helpers/helper-mrg2/run/helper"
    printf 'nested mrg2\n' >"$n/runs/a/helpers/helper-mrg2/run/worker-output.log"
    worktree_record "$n/runs/a/helpers/helper-mrg2/run/shift-worktree" "$wt_mrg2" "$br_mrg2" "$repo" "$sid"
    printf 'parent=a\nitem=stay\n' >"$n/runs/a/helpers/helper-stay/run/helper"
    printf 'nested stay\n' >"$n/runs/a/helpers/helper-stay/run/worker-output.log"
    worktree_record "$n/runs/a/helpers/helper-stay/run/shift-worktree" "$wt_stay" "$br_stay" "$repo" "$sid"
    printf 'parent=b\nitem=oth1\n' >"$n/runs/b-helper-oth1/run/helper"
    worktree_record "$n/runs/b-helper-oth1/run/shift-worktree" "$wt_oth" "$br_oth" "$repo" other
    printf '# Punch List — a\n\n## Items\n- [x] **1. a first.** <!-- id: a001 -->\n' >"$n/runs/a/punch-list.md"
    rm -f "$n/runs/a/run/.shift-armed"
    printf 'shiftId=%s\n' "$sid" >"$n/runs/a/run/.ended"
    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$root" --date 2026-12-05 --run a
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$root" -Date 2026-12-05 -Run a
    fi
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    [ ! -e "$wt_shift" ]
    [ ! -e "$wt_mrg1" ]
    [ ! -e "$wt_mrg2" ]
    [ -d "$wt_stay" ]
    [ -d "$wt_oth" ]
    git -C "$repo" show-ref --verify --quiet "refs/heads/$br_shift"
    git -C "$repo" show-ref --verify --quiet "refs/heads/$br_mrg1"
    git -C "$repo" show-ref --verify --quiet "refs/heads/$br_mrg2"
    git -C "$repo" show-ref --verify --quiet "refs/heads/$br_stay"
    git -C "$repo" show-ref --verify --quiet "refs/heads/$br_oth"
    printf '%s\n' "$output" | grep -qF "removed the shift worktree $wt_shift; branch $br_shift is merged and kept" || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "removed the helper worktree $wt_mrg1; branch $br_mrg1 is merged and kept" || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "removed the helper worktree $wt_mrg2; branch $br_mrg2 is merged and kept" || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "kept the helper worktree $wt_stay: branch $br_stay is not merged into $repo" || { printf '%s\n' "$output"; return 1; }
    ! printf '%s\n' "$output" | grep -qF "$wt_oth" || { printf '%s\n' "$output"; return 1; }
    arc="$n/archive/2026-12-05"
    [ ! -e "$n/runs/a" ]
    [ ! -e "$n/runs/a-helper-mrg1" ]
    grep -qF 'legacy mrg1' "$arc/runs/a/helpers/helper-mrg1/run/worker-output.log"
    grep -qF 'nested mrg2' "$arc/runs/a/helpers/helper-mrg2/run/worker-output.log"
    grep -qF 'nested stay' "$arc/runs/a/helpers/helper-stay/run/worker-output.log"
    [ ! -e "$arc/runs/a/run/shift-worktree" ]
    [ ! -e "$arc/runs/a/helpers/helper-mrg1/run/shift-worktree" ]
    [ ! -e "$arc/runs/a/helpers/helper-mrg2/run/shift-worktree" ]
    grep -qF "path=$wt_stay" "$arc/runs/a/helpers/helper-stay/run/shift-worktree"
    [ -f "$n/runs/b-helper-oth1/run/shift-worktree" ]
  done
}

# The folders and the branches were removed before Archive ran. That is not a refusal: each one is
# reported as already removed, the records are cleared, and the run still files. A branch that is
# gone while its folder remains is the same report, and the folder is left where it is.
@test "archive reports worktrees already removed when a finished run's folders and branches were deleted by hand, on both hosts" {
  local shell p root n repo sid trees br_shift br_gone br_left wt_shift wt_gone wt_left arc
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(two_runs "archive-helper-gone-$shell")"
    root="$(cd -P "$p" && pwd)"
    n="$root/.nightshift"
    repo="$root"
    sid=sidgone1
    trees="$n/worktrees"
    mkdir -p "$trees"
    br_shift=shift/gone-shift
    br_gone=shift/gone-helper-gone
    br_left=shift/gone-helper-left
    wt_shift="$trees/$sid"
    wt_gone="$trees/$sid-gone"
    wt_left="$trees/$sid-left"
    linked_note "$repo" "$br_shift" "$wt_shift" shift.txt
    linked_note "$repo" "$br_gone" "$wt_gone" gone.txt
    linked_note "$repo" "$br_left" "$wt_left" left.txt
    rm -rf "$wt_shift" "$wt_gone"
    git -C "$repo" worktree prune
    git -C "$repo" branch -D "$br_shift" "$br_gone"
    git -C "$repo" update-ref -d "refs/heads/$br_left"
    worktree_record "$n/runs/a/run/shift-worktree" "$wt_shift" "$br_shift" "$repo" "$sid"
    mkdir -p "$n/runs/a/helpers/helper-gone/run" "$n/runs/a/helpers/helper-left/run"
    printf 'parent=a\nitem=gone\n' >"$n/runs/a/helpers/helper-gone/run/helper"
    printf 'gone log\n' >"$n/runs/a/helpers/helper-gone/run/worker-output.log"
    worktree_record "$n/runs/a/helpers/helper-gone/run/shift-worktree" "$wt_gone" "$br_gone" "$repo" "$sid"
    printf 'parent=a\nitem=left\n' >"$n/runs/a/helpers/helper-left/run/helper"
    printf 'left log\n' >"$n/runs/a/helpers/helper-left/run/worker-output.log"
    worktree_record "$n/runs/a/helpers/helper-left/run/shift-worktree" "$wt_left" "$br_left" "$repo" "$sid"
    printf '# Punch List — a\n\n## Items\n- [x] **1. a first.** <!-- id: a001 -->\n' >"$n/runs/a/punch-list.md"
    rm -f "$n/runs/a/run/.shift-armed"
    printf 'shiftId=%s\n' "$sid" >"$n/runs/a/run/.ended"
    if [ "$shell" = posix ]; then
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$ARCHIVE_SH" --project "$root" --date 2026-12-05 --run a
    else
      run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$root" -Date 2026-12-05 -Run a
    fi
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "the shift worktree $wt_shift was already removed" || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "the helper worktree $wt_gone was already removed" || { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output" | grep -qF "the helper worktree $wt_left was already removed" || { printf '%s\n' "$output"; return 1; }
    ! printf '%s\n' "$output" | grep -qF 'kept the ' || { printf '%s\n' "$output"; return 1; }
    [ ! -e "$wt_shift" ]
    [ ! -e "$wt_gone" ]
    [ -d "$wt_left" ]
    ! git -C "$repo" show-ref --verify --quiet "refs/heads/$br_shift" || false
    ! git -C "$repo" show-ref --verify --quiet "refs/heads/$br_gone" || false
    ! git -C "$repo" show-ref --verify --quiet "refs/heads/$br_left" || false
    arc="$n/archive/2026-12-05"
    [ ! -e "$n/runs/a" ] || { find "$n/runs/a"; printf '%s\n' "$output"; return 1; }
    [ -f "$arc/runs/a/punch-list.md" ]
    [ ! -e "$arc/runs/a/run/shift-worktree" ]
    [ ! -e "$arc/runs/a/helpers/helper-gone/run/shift-worktree" ]
    [ ! -e "$arc/runs/a/helpers/helper-left/run/shift-worktree" ]
    grep -qF 'left log' "$arc/runs/a/helpers/helper-left/run/worker-output.log"
  done
}
