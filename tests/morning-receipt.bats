load helpers

RECEIPT="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/morning-receipt.sh"

# A project whose punch list names two gate commands and whose boxes are all ticked.
gated_project() { # <name>
  local p
  p="$(new_project "$1")"
  cat >"$p/.nightshift/punch-list.md" <<'MD'
# Punch list

## Gates

- Item gate: `npm test` and `npm run lint`

## Items

- [x] Tidy the changelog
MD
  printf '%s' "$p"
}

# write_shift_policy <project> <verificationLevel>
write_shift_policy() {
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T02:30:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"%s","toolingPolicy":"existing-tools"}\n' \
    "$2" >"$1/.nightshift/shift-policy.json"
}

@test "a shift with no policy names the punch-list gates as its gate" {
  p="$(gated_project receipt-no-policy)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Gates: npm run lint, npm test (punch list)'* ]] || false
}

@test "a shift with no policy reports why nothing was verified" {
  p="$(gated_project receipt-no-policy-verified)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Policy record: absent — the shift wrote no policy'* ]] || false
  [[ "$output" == *'- Verified: none — no shift policy was written'* ]] || false
}

@test "a shift with no policy credits the owner with disabling nothing" {
  p="$(gated_project receipt-no-policy-disabled)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Disabled by owner: none'* ]] || false
}

@test "a policy that chose verification none names the gates it disabled" {
  p="$(gated_project receipt-level-none)"
  write_shift_policy "$p" none
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Policy record: accepted'* ]] || false
  [[ "$output" == *'- Verified: none — verification level none (owner)'* ]] || false
  [[ "$output" == *'- Disabled by owner: npm run lint, npm test'* ]] || false
  [[ "$output" != *'- Gates:'* ]] || false
}

@test "a policy that kept verification on disables nothing" {
  p="$(gated_project receipt-level-final)"
  write_shift_policy "$p" final
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Verified: none — verification level final (owner)'* ]] || false
  [[ "$output" == *'- Disabled by owner: none'* ]] || false
}

@test "report names a missing evidence file on the morning receipt" {
  p="$(new_project morning-evidence)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
# Punch list

## Items

- [x] **Shot.** <!-- id: ab12 -->
  - Evidence: the screen `shot.png` check: report
EOF
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'evidence: missing shot.png'* ]] || false

  printf '## Items\n\n- [x] **Shot.** <!-- id: ab12 -->\n  - Evidence: the screen `shot.png`\n' >"$p/.nightshift/punch-list.md"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" != *'evidence: missing shot.png'* ]] || false
}

@test "every missing evidence file of an item is named on one line, comma-separated" {
  p="$(new_project morning-evidence-many)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
# Punch list

## Items

- [x] **Shots.** <!-- id: ab13 -->
  - Evidence: `a.png` `b.png` `c.png` check: report
EOF
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'  - evidence: missing a.png, missing b.png, missing c.png'* ]] || { printf '%s\n' "$output"; return 1; }
}

@test "a shift with no policy and no gates states the same reason without a gate line" {
  p="$(new_project receipt-no-gates)"
  printf '# Punch list\n\n## Items\n\n- [x] Tidy the changelog\n' >"$p/.nightshift/punch-list.md"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" != *'- Gates:'* ]] || false
  [[ "$output" == *'- Verified: none — no shift policy was written'* ]] || false
  [[ "$output" == *'- Disabled by owner: none'* ]] || false
}

# The morning page is the one artefact an owner reads without being asked, so the two renderers
# have to agree on it byte for byte. They did not: the Windows reader read the opportunity map's
# commented-out example as a live `building` entry and printed the template's own placeholders,
# and it named the workspace as the work target where the POSIX renderer, unable to resolve one,
# said nothing.
@test "both renderers write the same morning page" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  local posix win a b
  posix="$(gated_project receipt-parity-posix)"
  win="$(gated_project receipt-parity-win)"
  for p in "$posix" "$win"; do
    # The map as Setup scaffolds it: every entry shape lives inside one HTML comment, and the
    # example the comment carries is `Status: building`.
    cp "$BATS_TEST_DIRNAME/../plugins/nightshift/skills/nightshift/references/templates/opportunity-map.md" \
      "$p/.nightshift/opportunity-map.md"
    write_shift_policy "$p" none
  done

  run bash "$RECEIPT" --project "$posix" --out "$posix/m.md"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  run pwsh -NoProfile -NonInteractive -File \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/morning-receipt.ps1" \
    -Project "$win" -Out "$win/m.md"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }

  # Each page names its own workspace and its own repository's commits; everything else has to
  # match.
  a="$(sed -e "s|$posix|WS|g" -e "s|$(git -C "$posix" log --format=%h -n1)|HASH|g" "$posix/m.md")"
  b="$(sed -e "s|$win|WS|g" -e "s|$(git -C "$win" log --format=%h -n1)|HASH|g" "$win/m.md")"
  diff -u <(printf '%s\n' "$a") <(printf '%s\n' "$b")

  # And neither leaks the template it read past.
  ! printf '%s' "$a" | grep -qF '<title>' || false
  ! printf '%s' "$b" | grep -qF '<title>' || false
}

FIX="$BATS_TEST_DIRNAME/fixtures/morning-receipt"
RECEIPTS_LINE='Receipts:
- [index](./README.md)
- Policy record: '
ITEM_LINE='- 2. Make the packed Node-only build reproducible. — ticked'

policy_fixture_project() { # <name> <policy-file-or-absent>
  local p
  p="$(new_project "$1")"
  cp "$FIX/punch-list.md" "$p/.nightshift/punch-list.md"
  case "$2" in
    absent) ;;
    *) cp "$FIX/$2" "$p/.nightshift/shift-policy.json" ;;
  esac
  printf '%s' "$p"
}

@test "an accepted policy is named on the page and every item has its line" {
  p="$(policy_fixture_project receipt-policy-accepted shift-policy-valid.json)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *"$RECEIPTS_LINE"* ]] || false
  [[ "$output" == *"$ITEM_LINE"* ]] || false
  [[ "$output" == *'- Policy record: accepted'* ]] || false
  [[ "$output" == *'- Shift: 9f2c40ab77e51d63'* ]] || false
  [[ "$output" == *"- Started: $(lib ns_local_time 1788316200 second)"* ]] || false
  [[ "$output" != *'no shift policy was written'* ]] || false
}

@test "an absent policy is named as absent and still lists every item" {
  p="$(policy_fixture_project receipt-policy-absent absent)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *"$RECEIPTS_LINE"* ]] || false
  [[ "$output" == *"$ITEM_LINE"* ]] || false
  [[ "$output" == *'- Policy record: absent — the shift wrote no policy'* ]] || false
  [[ "$output" == *'- Verified: none — no shift policy was written'* ]] || false
  [[ "$output" != *'- Shift: 9f2c40ab77e51d63'* ]] || false
}

@test "unreadable and schema-failing policies are named as malformed and still render the page" {
  local kind
  for kind in shift-policy-malformed.json shift-policy-schema-fail.json; do
    p="$(policy_fixture_project "receipt-policy-$kind" "$kind")"
    run bash "$RECEIPT" --project "$p" --view owner
    [ "$status" -eq 0 ]
    [[ "$output" == *"$RECEIPTS_LINE"* ]] || false
    [[ "$output" == *"$ITEM_LINE"* ]] || false
    [[ "$output" == *'- Policy record: malformed — the policy file is present but unreadable or fails the schema'* ]] || false
    [[ "$output" == *'- Verified: none — the policy file is present but unreadable or fails the schema'* ]] || false
    [[ "$output" != *'no shift policy was written'* ]] || false
    [[ "$output" != *'- Shift: 9f2c40ab77e51d63'* ]] || false
    [[ "$output" == *'- Items: 1 ticked, 1 open'* ]] || false
  done
}

@test "after clock-out only the ended shift's own archived policy is read" {
  p="$(policy_fixture_project receipt-policy-archived absent)"
  rm -f "$p/.nightshift/.shift-armed"
  a="$p/.nightshift/archive"
  mkdir -p "$a/2026-09-01" "$a/2026-09-02"
  # An earlier night, filed under its own id.
  jq '.shiftId = "1111111111111111"' "$FIX/shift-policy-valid.json" >"$a/2026-09-01/shift-policy-1111111111111111.json"

  # This shift wrote no policy, so its ending names no id: the earlier night's is not its record.
  : >"$p/.nightshift/.ended"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Policy record: absent — the shift wrote no policy'* ]] || false
  [[ "$output" != *'1111111111111111'* ]] || false

  # An ending that names another id finds nothing of its own either.
  printf 'shiftId=2222222222222222\narchiveRoot=archive\narchiveLayout=date\n' >"$p/.nightshift/.ended"
  run bash "$RECEIPT" --project "$p" --view owner
  [[ "$output" == *'- Policy record: absent — the shift wrote no policy'* ]] || false
  [[ "$output" != *'1111111111111111'* ]] || false

  # The ended shift's own filed snapshot is the record.
  cp "$FIX/shift-policy-valid.json" "$a/2026-09-02/shift-policy-9f2c40ab77e51d63.json"
  printf 'shiftId=9f2c40ab77e51d63\narchiveRoot=archive\narchiveLayout=date\n' >"$p/.nightshift/.ended"
  run bash "$RECEIPT" --project "$p" --view owner
  [[ "$output" == *'- Policy record: accepted'* ]] || false
  [[ "$output" == *'- Shift: 9f2c40ab77e51d63'* ]] || false

  # A file under that name that holds another shift's snapshot is not this shift's.
  jq '.shiftId = "1111111111111111"' "$FIX/shift-policy-valid.json" >"$a/2026-09-02/shift-policy-9f2c40ab77e51d63.json"
  run bash "$RECEIPT" --project "$p" --view owner
  [[ "$output" == *'- Policy record: absent — the shift wrote no policy'* ]] || false
  [[ "$output" != *'1111111111111111'* ]] || false

  # A shift the schema identifies by UUID is found the same way.
  uuid=123e4567-e89b-12d3-a456-426614174000
  jq --arg id "$uuid" '.shiftId = $id' "$FIX/shift-policy-valid.json" >"$a/2026-09-02/shift-policy-$uuid.json"
  printf 'shiftId=%s\narchiveRoot=archive\narchiveLayout=date\n' "$uuid" >"$p/.nightshift/.ended"
  run bash "$RECEIPT" --project "$p" --view owner
  [[ "$output" == *'- Policy record: accepted'* ]] || false
  [[ "$output" == *"- Shift: $uuid"* ]] || false
}

# verdict_project <name> — a shift with usage marks and pauses, a history of commits, a wrapped
# parking-lot entry, snags, and a shift log that records interruptions and a handover.
VERDICT_NOW=1790000000
verdict_project() {
  local p ns i
  p="$(new_project "$1")"
  ns="$p/.nightshift"
  rm -f "$ns/.shift-armed"
  mkdir -p "$ns/receipts" "$ns/usage"
  cat >"$ns/punch-list.md" <<'MD'
# Punch list

## Gates

- Item gate: `npm test`

## Items

- [x] **1. Add the parser.** <!-- id: a1b2 -->
- [x] **2. Wire the parser into the CLI.** <!-- id: c3d4 -->
- [ ] **3. Document the flags.** <!-- id: e5f6 -->
MD
  printf '# 1. Add the parser.\n' >"$ns/receipts/a1b2-add-the-parser.md"
  cat >"$ns/parking-lot.md" <<'MD'
# Parking Lot

---

- Ship the parser behind a flag because the CLI cannot complete anywhere but a
  POSIX shell today, and Windows users would see a broken command.
  - Default: flag off until the Windows path lands
  - Rollback: delete the flag
- [notice] 2026-09-24 03:00 — the shift session died and the watchman revived it.
- An answered question · answered 2026-09-24

**The schema promises a replay check that nothing implements.** Start never refuses a
reused id. Default chosen: not built in this shift.
MD
  cat >"$ns/snag-log.md" <<'MD'
# Snag Log

---

- Old finding · evidence · rejected-because noisy · 2020-01-01
- Parser drops a trailing comma · tests/parse.bats · fixed in abc123 · 2026-09-24
- CLI help is stale for --flag · docs/cli.md · accepted-tradeoff the flag is renamed in item 3 · 2026-09-24
- Windows path untested · no pwsh on the runner
  still open after the shift · 2026-09-24
MD
  cat >"$ns/shift-log.md" <<'MD'
# Shift Log
2026-09-21 10:00:00 · watchman: site dead quiet mid-shift — resume attempt 1 (resume)
2026-09-21T14:12:20Z shift started — 3 items
2026-09-21 18:01:00 · watchman: site dead quiet mid-shift — resume attempt 1 (resume)
2026-09-21T18:05:00Z · item 1 done — install the parser
2026-09-21 18:30:00 · stall warning — session active, no durable checkpoint since the last 3 stop attempts, 1/3 done; keeping shift open
2026-09-21T19:00:00Z · handover — item 3 half done; next: write the flags table
2026-09-21 19:10:00 · stopped by owner
MD
  printf '%s\tarm\t\n' "$VERDICT_NOW" >"$ns/usage/marks.tsv"
  printf '%s\t1. Add the parser.\tinput=100,output=50\ttick\n' "$((VERDICT_NOW + 600))" >>"$ns/usage/marks.tsv"
  printf '%s\t2. Wire the parser into the CLI.\tinput=300,output=90\ttick\n' "$((VERDICT_NOW + 1800))" >>"$ns/usage/marks.tsv"
  printf '%s\t3. Document the flags.\tinput=400,output=120\tpause\n' "$((VERDICT_NOW + 3000))" >>"$ns/usage/marks.tsv"
  printf '%s\towner pressed Esc\n' "$((VERDICT_NOW + 700))" >"$ns/usage/pauses.tsv"
  printf '%s\tthe session ended and the shift was revived\n' "$((VERDICT_NOW + 1000))" >>"$ns/usage/pauses.tsv"
  printf '%s\towner pressed Esc\n' "$((VERDICT_NOW + 2000))" >>"$ns/usage/pauses.tsv"
  printf 'claude-t1\tclaude\tclaude-opus-5-5\ttranscript-incremental\t10\tinput=0,output=0\tinput=400,cache_read=12000,output=120\t\n' \
    >"$ns/usage/segments.tsv"
  printf 'shiftId=9f2c40ab77e51d63\n' >"$ns/.ended"
  TZ=UTC touch -t 202609211510.05 "$ns/.ended"
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-21T14:12:20Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools"}\n' \
    >"$ns/shift-policy.json"
  # A history that predates the shift, then two commits in item 1's span, one in item 2's, and a
  # larger one after the last mark.
  rm -rf "$p/.git"
  git -C "$p" init -q
  git -C "$p" config user.email dev@example.com
  git -C "$p" config user.name tester
  git -C "$p" config commit.gpgsign false
  _verdict_commit "$p" "$((VERDICT_NOW - 100000))" base.txt 1 'chore: base'
  _verdict_commit "$p" "$((VERDICT_NOW + 100))" parser.js 40 'feat: add the parser'
  _verdict_commit "$p" "$((VERDICT_NOW + 500))" parser.test.js 30 'test: cover the parser'
  _verdict_commit "$p" "$((VERDICT_NOW + 1200))" cli.js 5 'feat: wire the parser'
  _verdict_commit "$p" "$((VERDICT_NOW + 3500))" notes.md 200 'docs: late notes'
  printf '%s' "$p"
}

_verdict_commit() { # <project> <epoch> <file> <lines> <subject>
  local i
  for i in $(seq 1 "$4"); do printf 'line %s\n' "$i"; done >>"$1/$3"
  git -C "$1" add "$3"
  GIT_COMMITTER_DATE="@$2 +0000" GIT_AUTHOR_DATE="@$2 +0000" git -C "$1" commit -qm "$5"
}

@test "the morning page ends at the recorded end of the shift" {
  p="$(new_project receipt-ended-at)"
  printf '# Punch list\n\n## Items\n\n- [x] Tidy the changelog\n' >"$p/.nightshift/punch-list.md"
  bash -c '. "$1"; shift; "$@"' _ "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh" \
    ns_ended_record "$p/.nightshift" 9f2c40ab77e51d63 archive date
  at="$(bash -c '. "$1"; shift; "$@"' _ "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh" \
    ns_ended_field "$p" endedAt)"
  case "$at" in
    '' | *[!0-9]*) printf 'endedAt=%s\n' "$at"; return 1 ;;
  esac
  printf 'snagsAsked=1\n' >>"$p/.nightshift/.ended"
  TZ=UTC touch -t 202609211510.05 "$p/.nightshift/.ended"
  run env TZ=America/Sao_Paulo bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  want="$(env TZ=America/Sao_Paulo bash -c '. "$1"; ns_local_time "$2" second' _ \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh" "$at")"
  [[ "$output" == *"- Ended: $want"* ]] || { printf 'wanted %s\n%s\n' "$want" "$output"; return 1; }
  [[ "$output" != *'- Ended: 2026-09-21 12:10:05 (UTC-03:00)'* ]] || false

  printf 'shiftId=9f2c40ab77e51d63\n' >"$p/.nightshift/.ended"
  TZ=UTC touch -t 202609211510.05 "$p/.nightshift/.ended"
  run env TZ=America/Sao_Paulo bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Ended: 2026-09-21 12:10:05 (UTC-03:00)'* ]] || { printf '%s\n' "$output"; return 1; }
}

@test "the verdict names both ends of the shift in local time with its offset" {
  p="$(verdict_project verdict-times)"
  run env TZ=America/Sao_Paulo bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *$'## How it ended\n'* ]] || false
  # The arming mark, not the policy's earlier createdAt.
  [[ "$output" == *'- Started: 2026-09-21 11:13:20 (UTC-03:00)'* ]] || false
  [[ "$output" == *'- Ended: 2026-09-21 12:10:05 (UTC-03:00)'* ]] || false
}

@test "time and tokens split the pauses by reason, and the reasons sum to the total" {
  p="$(verdict_project verdict-usage)"
  run env TZ=America/Sao_Paulo bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Span: 2026-09-21 11:13:20 (UTC-03:00) → 2026-09-21 12:10:05 (UTC-03:00)'* ]] || false
  # Esc 700→1000 and 2000→3000, the revival 1000→1800: 2100s paused inside a 3405s wall.
  [[ "$output" == *$'- Working: 21m 45s\n- Paused: 35m 0s\n  - owner pressed Esc: 21m 40s\n  - the session ended and the shift was revived: 13m 20s\n- Wall: 56m 45s'* ]] || false
  [[ "$output" == *'| input | 400 |'* ]] || false
  [[ "$output" == *'| cache write | unavailable |'* ]] || false
  [[ "$output" == *'| cache read | 12.0k |'* ]] || false
  [[ "$output" == *'| reasoning | unavailable |'* ]] || false
  [[ "$output" == *'claude claude-opus-5-5 · 1 segment. Cache reads and cache writes are separate from the input figure; reasoning is inside output.'* ]] || false
}

@test "a measurement the owner turned off reads off, not unavailable" {
  p="$(verdict_project verdict-off)"
  jq '.receipts.usage = "off" | .receipts.duration = "off"' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *$'## Time and tokens\n\n- Time: off\n- Tokens: off\n'* ]] || false
  [[ "$output" != *'| Tokens | Amount |'* ]] || false
}

@test "every item has one line, linked only to a receipt that exists" {
  p="$(verdict_project verdict-items)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *$'## Items\n\n- [1. Add the parser.](./a1b2-add-the-parser.md) — ticked\n- 2. Wire the parser into the CLI. — ticked\n- 3. Document the flags. — open\n'* ]] || false
  local link
  for link in $(printf '%s\n' "$output" | grep -o '](\./[^)]*\.md)' | sed 's/^](\.\///; s/)$//' | grep -v '^README.md$'); do
    [ -f "$p/.nightshift/receipts/$link" ] || { echo "dangling link: $link"; return 1; }
  done
}

@test "review first ranks changes by size and names the whole range" {
  p="$(verdict_project verdict-review)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  first="$(git -C "$p" log --format=%h -n1 HEAD~3)"
  last="$(git -C "$p" log --format=%h -n1)"
  late="$last"
  [[ "$output" == *"## Review first

- \`$late\` docs: late notes — 1 file, 200 lines (+200/-0), 1 commit
- [1. Add the parser.](./a1b2-add-the-parser.md) — 2 files, 70 lines (+70/-0), 2 commits
- 2. Wire the parser into the CLI. — 1 file, 5 lines (+5/-0), 1 commit
- Whole range: \`git log --stat $first^..$last\`"* ]] || false
}

@test "review first does not apply to an artifact shift" {
  p="$(verdict_project verdict-artifact)"
  printf 'artifact\n' >"$p/.nightshift/work-mode"
  run bash "$RECEIPT" --project "$p" --view artifact
  [ "$status" -eq 0 ]
  [[ "$output" == *$'## Review first\n\n- Does not apply: an artifact shift is reviewed through its receipts.\n'* ]] || false
  [[ "$output" != *'git log'* ]] || false
}

@test "interruptions come from the shift log, since the shift started" {
  p="$(verdict_project verdict-interruptions)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'## Interruptions

- 2026-09-21 18:01:00 · watchman: site dead quiet mid-shift — resume attempt 1 (resume)
- 2026-09-21 18:30:00 · stall warning — session active, no durable checkpoint since the last 3 stop attempts, 1/3 done; keeping shift open
- 2026-09-21 19:10:00 · stopped by owner
'* ]] || false
  [[ "$output" != *'2026-09-21 10:00:00'* ]] || false
  [[ "$output" != *'install the parser'* ]] || false
}

# truthful_project <name> — the verdict fixture ended by STOP after its session record was gone,
# with a Gates block that mixes commands with prose words and templates, and ten identical
# stall warnings in a row.
truthful_project() {
  local p ns i
  p="$(verdict_project "$1")"
  ns="$p/.nightshift"
  printf 'shiftId=9f2c40ab77e51d63\nhost=codex\n' >"$ns/.ended"
  TZ=UTC touch -t 202609211510.05 "$ns/.ended"
  cat >"$ns/punch-list.md" <<'MD'
# Punch list

## Gates

- After each fix, run the touched package's checks:
  `pnpm --filter @app/<pkg> exec tsc --noEmit` (or the package's
  `vue-tsc` / Angular type script), `pnpm --filter @app/<pkg> exec eslint <paths>`.
- Parity: `node scripts/check-parts-parity.mjs`, `pnpm check:boundary`.
- Diff against `origin/main`; poll the scan to `SUCCESS`; shell files end in `.sh`.

## Items

- [x] **1. Add the parser.** <!-- id: a1b2 -->
- [x] **2. Wire the parser into the CLI.** <!-- id: c3d4 -->
- [ ] **3. Document the flags.** <!-- id: e5f6 -->
MD
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-21T14:12:20Z","source":"composition","deadlineEpoch":null,"verificationLevel":"none","toolingPolicy":"existing-tools"}\n' \
    >"$ns/shift-policy.json"
  for i in 0 1 2 3 4 5 6 7 8 9; do
    printf '2026-09-21 20:0%s:00 · stall warning — session active, no durable checkpoint since the last 3 stop attempts, 1/3 done; keeping shift open\n' "$i" \
      >>"$ns/shift-log.md"
  done
  printf '%s' "$p"
}

@test "the morning page names a STOP ending's host, only the gate's commands, and each repeat once" {
  p="$(truthful_project verdict-truthful)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Host: codex'* ]] || false
  [[ "$output" == *'- Disabled by owner: node scripts/check-parts-parity.mjs, pnpm check:boundary'$'\n'* ]] || false
  [[ "$output" == *'- 2026-09-21 20:00:00 to 20:09:00 · stall warning — session active, no durable checkpoint since the last 3 stop attempts, 1/3 done; keeping shift open (10 times)'* ]] || false
  [ "$(printf '%s\n' "$output" | grep -c 'stall warning')" = 2 ]
  command -v pwsh >/dev/null 2>&1 || return 0
  run pwsh -NoProfile -NonInteractive -File \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/morning-receipt.ps1" -Project "$p" -View owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'- Host: codex'* ]] || false
  [[ "$output" == *'- Disabled by owner: node scripts/check-parts-parity.mjs, pnpm check:boundary'* ]] || false
  [[ "$output" == *'- 2026-09-21 20:00:00 to 20:09:00 · stall warning — session active, no durable checkpoint since the last 3 stop attempts, 1/3 done; keeping shift open (10 times)'* ]] || false
}

@test "parked decisions render in full, with the default and the rollback" {
  p="$(verdict_project verdict-parked)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'## Decisions for you

- Ship the parser behind a flag because the CLI cannot complete anywhere but a POSIX shell today, and Windows users would see a broken command.
  - Default: flag off until the Windows path lands
  - Rollback: delete the flag
- **The schema promises a replay check that nothing implements.** Start never refuses a reused id. Default chosen: not built in this shift.
'* ]] || false
  [[ "$output" != *'[notice]'* ]] || false
  [[ "$output" != *'An answered question'* ]] || false
}

@test "found but not fixed lists this shift's unfixed snags with their reason" {
  p="$(verdict_project verdict-snags)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'## Found but not fixed

- CLI help is stale for --flag — accepted-tradeoff the flag is renamed in item 3
- Windows path untested — open
'* ]] || false
  [[ "$output" != *'Old finding'* ]] || false
  [[ "$output" != *'trailing comma'* ]] || false
}

@test "next step carries the open items and the handover line" {
  p="$(verdict_project verdict-next)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'## Next step

- 3. Document the flags.
- Handover: 2026-09-21T19:00:00Z · handover — item 3 half done; next: write the flags table'* ]] || false
}

@test "the owner view orders every verdict section" {
  p="$(verdict_project verdict-order)"
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | grep '^## ' | tr '\n' '|')" = \
    '## How it ended|## Time and tokens|## Items|## Review first|## Interruptions|## Decisions for you|## Found but not fixed|## Next step|' ]
}

@test "both renderers write the same verdict in every view" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  local view a b
  p="$(verdict_project verdict-parity)"
  for view in owner reviewer release artifact; do
    a="$(bash "$RECEIPT" --project "$p" --view "$view")"
    b="$(pwsh -NoProfile -NonInteractive -File \
      "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/morning-receipt.ps1" \
      -Project "$p" -View "$view")"
    diff -u <(printf '%s\n' "$a") <(printf '%s\n' "$b")
  done
}

# switch_project <name> <jq filter> — a shift with one ticked and one open item, a policy that names
# it, and the owner's receipts and handoff switches set by the filter.
switch_project() {
  local p
  p="$(new_project "$1")"
  printf '## Items\n- [x] **1. first.**\n- [ ] **2. done.**\n' >"$p/.nightshift/punch-list.md"
  write_shift_policy "$p" final
  jq "$2" "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  printf '%s' "$p"
}

# work_through <project> — the stop that finds item 1 ticked and holds for item 2, then the stop
# that finds every box ticked and clocks the shift out.
work_through() {
  run gate "$1"
  is_block "$output"
  printf '## Items\n- [x] **1. first.**\n- [x] **2. done.**\n' >"$1/.nightshift/punch-list.md"
  run gate "$1"
  is_release
}

@test "receipts off: the morning page is still written, with no item receipt or index beside it" {
  p="$(switch_project switch-receipts-off '.receipts.enabled = false')"
  work_through "$p"
  page="morning-$(date '+%Y-%m-%d')-9f2c40ab77e51d63.md"
  [ "$(ls "$p/.nightshift/receipts")" = "$page" ]
  grep -qxF -- '- 1. first. — ticked' "$p/.nightshift/receipts/$page"
  # Usage accounting belongs to the receipts, so the page has no time and tokens to report.
  [ ! -e "$p/.nightshift/usage/marks.tsv" ]
  ! grep -q '^## Time and tokens' "$p/.nightshift/receipts/$page" || false
  # With no item spans to charge them to, each commit stands on its own line.
  grep -qE '^- `[0-9a-f]+` init — ' "$p/.nightshift/receipts/$page"
}

@test "handoff off: the item receipts and their index stand, and no page is written" {
  p="$(switch_project switch-handoff-off '.handoff.enabled = false')"
  work_through "$p"
  r="$p/.nightshift/receipts"
  [ -f "$r/1-first.md" ]
  [ -f "$r/2-done.md" ]
  grep -qF '| 2. done. | ticked |' "$r/README.md"
  ! grep -q '^Shift summary:' "$r/README.md" || false
  [ -z "$(find "$r" -name 'morning-*')" ]
  grep -qF 'morning receipt disabled by the owner (handoff.enabled)' "$p/.nightshift/shift-log.md"
}

@test "both off: no page, no item receipt and no index, and every other record stands" {
  p="$(switch_project switch-both-off '.receipts.enabled = false | .handoff.enabled = false')"
  work_through "$p"
  [ -z "$(ls -A "$p/.nightshift/receipts" 2>/dev/null)" ]
  grep -qF 'morning receipt disabled by the owner (handoff.enabled)' "$p/.nightshift/shift-log.md"
  [ -f "$p/.nightshift/.ended" ]
  [ -f "$p/.nightshift/archive/$(date '+%Y-%m-%d')/shift-policy.json" ]
}

@test "the reviewer and release views carry only their own sections" {
  p="$(verdict_project verdict-views)"
  run bash "$RECEIPT" --project "$p" --view reviewer
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | grep '^## ' | tr '\n' '|')" = '## Review first|' ]
  run bash "$RECEIPT" --project "$p" --view release
  [ "$status" -eq 0 ]
  # No ledger, so no comparison: the release reader sees how the shift ended.
  [ "$(printf '%s\n' "$output" | grep '^## ' | tr '\n' '|')" = '## How it ended|' ]
}

@test "an owner section list can pick the verdict sections" {
  p="$(verdict_project verdict-sections)"
  jq '.handoff.sections = ["next", "usage"]' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$RECEIPT" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | grep '^## ' | tr '\n' '|')" = '## Next step|## Time and tokens|' ]
}

# commit_lines <project> <epoch> <file> <lines> <subject>
commit_lines() {
  local i
  for i in $(seq 1 "$4"); do printf 'line %s\n' "$i"; done >>"$1/$3"
  git -C "$1" add "$3"
  GIT_COMMITTER_DATE="@$2 +0000" GIT_AUTHOR_DATE="@$2 +0000" \
    git -C "$1" -c user.email=dev@example.com -c user.name=tester -c commit.gpgsign=false commit -qm "$5"
}

session_receipt() { # <project> <file> <body>
  mkdir -p "$1/.nightshift/receipts"
  printf '%s\n' "$3" >"$1/.nightshift/receipts/$2"
}

@test "review first ranks a troubled item above a larger quiet change" {
  local p now u
  now=1700000000
  p="$(new_project morning-trouble)"
  GIT_COMMITTER_DATE="@$((now - 10000)) +0000" GIT_AUTHOR_DATE="@$((now - 10000)) +0000" \
    git -C "$p" commit -q --allow-empty --amend -m init
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [x] **1. Quiet.** <!-- id: aa11 -->
- [x] **2. Large.** <!-- id: bb22 -->
EOF
  u="$p/.nightshift/usage"
  mkdir -p "$u"
  printf '%s\tarm\n%s\t1. Quiet.\n%s\t2. Large.\n' "$now" "$((now + 200))" "$((now + 400))" >"$u/marks.tsv"
  commit_lines "$p" "$((now + 100))" quiet.txt 2 'feat: quiet'
  commit_lines "$p" "$((now + 300))" large.txt 8 'feat: large'
  session_receipt "$p" 01-quiet-aa11.md '# 1. Quiet.

<!-- usage -->
<!-- session-data
- 1 100 200 100 - - ticked parked=1 paused=0
-->
<!-- /usage -->'
  session_receipt "$p" 02-large-bb22.md '# 2. Large.

<!-- usage -->
<!-- session-data
- 1 300 400 100 - - ticked paused=0
-->
<!-- /usage -->'
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'— ticked · 1 parked decision'* ]] || false
  [[ "$output" == *$'— ticked\n'* ]] || false
  review="$(printf '%s\n' "$output" | awk '/^## Review first$/ { on=1; next } /^## / { if (on) exit } on')"
  quiet="$(printf '%s\n' "$review" | grep -n 'Quiet' | head -1 | cut -d: -f1)"
  large="$(printf '%s\n' "$review" | grep -n 'Large' | head -1 | cut -d: -f1)"
  [ -n "$quiet" ] && [ -n "$large" ] && [ "$quiet" -lt "$large" ]
}

@test "an item with three sessions names the pause on the morning page" {
  local p
  p="$(new_project morning-pause)"
  printf '## Items\n\n- [x] **1. Waited.** <!-- id: cc33 -->\n' >"$p/.nightshift/punch-list.md"
  session_receipt "$p" 01-waited-cc33.md '# 1. Waited.

<!-- usage -->
<!-- session-data
- 1 100 200 50 - - ticked paused=0
- 1 200 400 50 - - ticked paused=600 why=usage%20limit
- 1 400 500 50 - - ticked paused=0
-->
<!-- /usage -->'
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *'· 3 sessions · paused 10m 0s (usage limit)'* ]] || false
}

@test "missing evidence ranks above a parked item and a larger commit" {
  local p now u
  now=1700001000
  p="$(new_project morning-evidence-rank)"
  GIT_COMMITTER_DATE="@$((now - 10000)) +0000" GIT_AUTHOR_DATE="@$((now - 10000)) +0000" \
    git -C "$p" commit -q --allow-empty --amend -m init
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [x] **1. Missing.** <!-- id: dd44 -->
  - Evidence: the screen `shot.png` check: report
- [x] **2. Parked.** <!-- id: ee55 -->
- [x] **3. Biggest.** <!-- id: ff66 -->
EOF
  u="$p/.nightshift/usage"
  mkdir -p "$u"
  printf '%s\tarm\n%s\t1. Missing.\n%s\t2. Parked.\n%s\t3. Biggest.\n' \
    "$now" "$((now + 100))" "$((now + 300))" "$((now + 500))" >"$u/marks.tsv"
  commit_lines "$p" "$((now + 200))" small.txt 2 'feat: small'
  commit_lines "$p" "$((now + 400))" big.txt 20 'feat: big'
  session_receipt "$p" 02-parked-ee55.md '# 2. Parked.

<!-- usage -->
<!-- session-data
- 1 200 300 50 - - ticked parked=2 paused=0
-->
<!-- /usage -->'
  session_receipt "$p" 03-biggest-ff66.md '# 3. Biggest.

<!-- usage -->
<!-- session-data
- 1 400 500 50 - - ticked paused=0
-->
<!-- /usage -->'
  run bash "$RECEIPT" --project "$p" --view owner
  [ "$status" -eq 0 ]
  review="$(printf '%s\n' "$output" | awk '/^## Review first$/ { on=1; next } /^## / { if (on) exit } on')"
  missing="$(printf '%s\n' "$review" | grep -n 'no commits' | head -1 | cut -d: -f1)"
  parked="$(printf '%s\n' "$review" | grep -n '2 parked decisions' | head -1 | cut -d: -f1)"
  biggest="$(printf '%s\n' "$review" | grep -n '20 lines' | head -1 | cut -d: -f1)"
  [ -n "$missing" ] && [ -n "$parked" ] && [ -n "$biggest" ]
  [ "$missing" -lt "$parked" ] && [ "$parked" -lt "$biggest" ]
  [[ "$output" == *'1 evidence problem, no commits'* ]] || false
}

@test "an unreadable receipt is an evidence check that failed" {
  local p receipt
  p="$(new_project morning-evidence-unreadable)"
  printf '## Items\n\n- [x] **1. Shot.** <!-- id: ab12 -->\n  - Evidence: the screen `shot.png` check: report\n' \
    >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/receipts"
  receipt="$p/.nightshift/receipts/01-shot-ab12.md"
  printf '# 1. Shot.\n' >"$receipt"
  chmod 000 "$receipt"
  run bash "$RECEIPT" --project "$p" --view owner
  chmod 644 "$receipt"
  [ "$status" -eq 0 ]
  [[ "$output" == *'evidence: could not be checked - '* ]] || { printf '%s\n' "$output"; return 1; }
  [[ "$output" != *'evidence: missing shot.png'* ]] || false
}

@test "an unknown argument or view is a usage error that writes nothing" {
  p="$(new_project mr-usage)"
  run bash "$RECEIPT" --project "$p" --colour
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'morning-receipt: unknown argument: --colour'
  run bash "$RECEIPT" --project "$p" --view boss
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'morning-receipt: view must be owner, reviewer, release, or artifact'
  [ -z "$(find "$p/.nightshift" -name 'morning-*.md')" ]
}
