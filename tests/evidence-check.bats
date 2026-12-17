#!/usr/bin/env bats
# Named evidence: check off leaves a tick alone, and block names a file that is not present.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
LIB="$ROOT/plugins/nightshift/lib/lib.sh"
CHECK="$ROOT/plugins/nightshift/lib/evidence-check.sh"
PS1="$ROOT/plugins/nightshift/lib/evidence-check.ps1"
MOD="$ROOT/plugins/nightshift/lib/Nightshift.psm1"

setup() {
  export XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/no-owner"
  export APPDATA="$BATS_TEST_TMPDIR/no-owner"
  mkdir -p "$XDG_CONFIG_HOME"
  # shellcheck disable=SC1090
  . "$LIB"
  # shellcheck disable=SC1090
  . "$CHECK"
}

write_item() { # <project> <evidence-line>
  cat >"$1/.nightshift/punch-list.md" <<EOF
## Items

- [x] **Shot.** <!-- id: ab12 -->
  - Evidence: $2
EOF
}

@test "a receipt read error never holds the stop: block parks it once, report only reports it" {
  p="$(new_project evidence-receipt-read-error)"
  ns="$p/.nightshift"
  punch="$ns/punch-list.md"
  lot="$(ns_layout_path "$ns" parking-lot)"
  write_item "$p" 'the output `proof.txt` check: report'
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  mkdir -p "${receipt%.md}"
  printf 'evidence\n' >"${receipt%.md}/proof.txt"
  printf '## Verification\n' >"$receipt"
  chmod a-r "$receipt"
  if [ -r "$receipt" ]; then skip 'requires a user that cannot read the receipt'; fi

  run ns_evidence_park_unreadable "$ns" "$p" "$punch"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ ! -f "$lot" ] || [ "$(grep -cF 'Shot.' "$lot")" -eq 0 ]
  run ns_evidence_receipt_text "$p" "$punch" "Shot."
  printf '%s\n' "$output" | grep -qF 'Evidence could not be checked: '

  write_item "$p" 'the output `proof.txt` check: block'
  run ns_evidence_hold "$p" "$punch"
  [ -z "$output" ]
  run ns_evidence_park_unreadable "$ns" "$p" "$punch"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'evidence could not be checked for Shot.; parked for the owner'
  run ns_evidence_park_unreadable "$ns" "$p" "$punch"
  [ "$(grep -cF 'Evidence for Shot. could not be checked' "$lot")" -eq 1 ]

  chmod u+r "$receipt"
  run ns_evidence_park_unreadable "$ns" "$p" "$punch"
  [ -z "$output" ]
  run ns_evidence_receipt_text "$p" "$punch" "Shot."
  [ "$output" = present ]
}

@test "check off ignores a missing file, and block names it" {
  p="$(new_project evidence-off)"
  punch="$p/.nightshift/punch-list.md"
  write_item "$p" 'the screen `shot.png`'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run ns_evidence_hold "$p" "$punch"
  [ -z "$output" ]

  write_item "$p" 'the screen `shot.png` check: block'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "missing shot.png" ]
  run ns_evidence_hold "$p" "$punch"
  printf '%s\n' "$output" | grep -qF 'Shot. is ticked and its evidence is not present: missing shot.png'

  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  dir="${receipt%.md}"
  mkdir -p "$dir"
  printf 'not an image' >"$dir/shot.png"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "type shot.png" ]
  printf '\211PNG\r\n\032\nxx' >"$dir/shot.png"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ -z "$output" ]

  ln -s shot.png "$dir/other.png"
  write_item "$p" 'the screen `other.png` check: block'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "link other.png" ]
  : >"$dir/notes.txt"
  write_item "$p" 'the screen `notes.txt` check: block'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "empty notes.txt" ]

  # Review is the agent's work, never a gate: the file is present, so the tick stands whatever the
  # receipt calls its sections.
  write_item "$p" 'the screen `shot.png` check: block review: on'
  mkdir -p "$(dirname "$receipt")"
  printf '## What I saw\n\nThe shot shows the change.\n' >"$receipt"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ -z "$output" ]

  # Any valid JSON is a JSON file, false and null included.
  for value in false null true '{}'; do
    printf '%s\n' "$value" >"$dir/result.json"
    write_item "$p" 'the result `result.json` check: block'
    run ns_evidence_problems "$p" "$punch" "Shot."
    [ -z "$output" ] || { echo "$value: $output"; return 1; }
  done
  printf '{not json' >"$dir/result.json"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "type result.json" ]

  write_item "$p" 'the screen kind: ui check: report'
  rm -f "$dir/shot.png"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "pattern ui" ]
  run ns_evidence_hold "$p" "$punch"
  [ -z "$output" ]

  write_item "$p" 'the screen kind: refactor check: block'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ -z "$output" ]
  run ns_evidence_receipt_text "$p" "$punch" "Shot."
  [ "$output" = "Nothing mechanical to check." ]
  run ns_evidence_hold "$p" "$punch"
  [ -z "$output" ]
}

@test "PowerShell names the same missing file" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh is not installed'
  fi
  p="$(new_project evidence-ps)"
  write_item "$p" 'the screen `shot.png` check: block'
  run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Get-NSEvidenceHold '$p' '$p/.nightshift/punch-list.md'"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'Shot. is ticked and its evidence is not present: missing shot.png' \
    || { printf '%s\n' "$output"; return 1; }
}

@test "PowerShell parks a ticked item whose owner kind cannot be read, and checks it against no other" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh is not installed'
  fi
  # screens is a kind only the owner has; ui is also a shipped one.
  for key in screens ui; do
    p="$(new_project "evidence-locked-$key")"
    printf '2\n' >"$p/.nightshift/state-version"
    kind="$p/.nightshift/catalogs/evidence/$key.md"
    mkdir -p "${kind%/*}"
    cp "$ROOT/plugins/nightshift/skills/nightshift/references/templates/evidence-kind.md" "$kind"
    chmod 000 "$kind"
    if [ -r "$kind" ]; then skip 'requires a user that cannot read the kind'; fi
    write_item "$p" "kind: $key check: block"
    run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Invoke-NSEvidenceParkUnreadable '$p/.nightshift' '$p' '$p/.nightshift/punch-list.md'; Get-NSEvidenceHold '$p' '$p/.nightshift/punch-list.md'"
    [ "$status" -eq 0 ]
    [ "$output" = 'evidence could not be checked for Shot.; parked for the owner, the tick stands' ] \
      || { printf '%s: %s\n' "$key" "$output"; return 1; }
    grep -F 'Evidence for Shot. could not be checked' "$(ns_layout_path "$p/.nightshift" parking-lot)" | grep -qF "$key.md"
  done
}

@test "a commented kind example is inert and an active rule still checks files on both runtimes" {
  p="$(new_project commented-kind)"
  printf '2\n' >"$p/.nightshift/state-version"
  kind="$p/.nightshift/catalogs/evidence/custom.md"
  mkdir -p "${kind%/*}"
  cp "$ROOT/plugins/nightshift/skills/nightshift/references/templates/evidence-kind.md" "$kind"
  write_item "$p" 'kind: custom check: block'
  run ns_catalog_entry_problems "$kind" fence:evidence-check
  [ "$status" -eq 0 ]
  run ns_evidence_hold "$p" "$p/.nightshift/punch-list.md"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  run _ns_evidence_block "$kind"
  [ -z "$output" ]

  if command -v pwsh >/dev/null 2>&1; then
    run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Get-NSCatalogEntryProblems -Path '$kind' -Rule fence:evidence-check; Get-NSEvidenceHold '$p' '$p/.nightshift/punch-list.md'; Get-NSEvidenceBlock '$kind'"
    [ "$status" -eq 0 ]
    [ -z "$output" ] || { printf '%s\n' "$output"; return 1; }
  fi

  # Inline comments, CRLF, and trailing fence whitespace have the same meaning in draft and run.
  printf '\r\n```evidence-check  <!-- active -->\r\nfiles:\t*.json<!-- extension -->\r\nmin:1\r\ntype:\tjson\r\n``` \t\r\n' >>"$kind"
  run ns_catalog_entry_problems "$kind" fence:evidence-check
  [ "$status" -eq 0 ]
  run _ns_evidence_block "$kind"
  [ "$output" = $'*.json\t1\tjson' ]
  run ns_evidence_problems "$p" "$p/.nightshift/punch-list.md" 'Shot.'
  [ "$output" = 'pattern custom' ]
  if command -v pwsh >/dev/null 2>&1; then
    run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Get-NSCatalogEntryProblems -Path '$kind' -Rule fence:evidence-check; Get-NSEvidenceProblems '$p' '$p/.nightshift/punch-list.md' 'Shot.'"
    [ "$status" -eq 0 ]
    [ "$output" = 'pattern custom' ] || { printf '%s\n' "$output"; return 1; }
  fi
  receipt="$(ns_receipt_path "$p" 'Shot.' ab12)"
  mkdir -p "${receipt%.md}"
  printf 'false\n' >"${receipt%.md}/result.json"
  run ns_evidence_hold "$p" "$p/.nightshift/punch-list.md"
  [ -z "$output" ]
  if command -v pwsh >/dev/null 2>&1; then
    run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Get-NSEvidenceHold '$p' '$p/.nightshift/punch-list.md'"
    [ "$status" -eq 0 ]
    [ -z "$output" ] || { printf '%s\n' "$output"; return 1; }
  fi
}

@test "check off leaves the receipt alone, and report names the missing file without blocking" {
  p="$(new_project evidence-report)"
  punch="$p/.nightshift/punch-list.md"
  write_item "$p" 'the screen `shot.png`'
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  mkdir -p "$(dirname "$receipt")"
  printf '# Shot.\n\nunchanged\n' >"$receipt"
  before="$(cat "$receipt")"
  ns_evidence_record "$p/.nightshift" "$p" "Shot."
  [ "$(cat "$receipt")" = "$before" ]
  run gate "$p"
  is_release

  write_item "$p" 'the screen `shot.png` check: report'
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  mkdir -p "$(dirname "$receipt")"
  printf '# Shot.\n\nunchanged\n' >"$receipt"
  ns_evidence_record "$p/.nightshift" "$p" "Shot."
  grep -qF 'missing shot.png' "$receipt"
  run ns_evidence_hold "$p" "$punch"
  [ -z "$output" ]
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/morning-receipt.sh" --project "$p" --view owner
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'evidence: missing shot.png'
}

@test "the item setting beats the shift setting" {
  p="$(new_project evidence-item-wins)"
  punch="$p/.nightshift/punch-list.md"
  jq '.receipts.evidence.check = "block"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.json.tmp"
  mv "$p/.nightshift/rules.json.tmp" "$p/.nightshift/rules.json"
  write_item "$p" 'the screen `shot.png` check: off'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ -z "$output" ]
  write_item "$p" 'the screen `shot.png`'
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "missing shot.png" ]
}

@test "hold closes as stopped and the shift can end; park writes one entry; note ticks with the reason" {
  p="$(new_project evidence-hold)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [ ] **Shot.** <!-- id: ab12 -->
  - Evidence: the screen `shot.png` check: block unavailable: hold
EOF
  run ns_evidence_unavailable "$p" "Shot." "no browser"
  [ "$output" = "hold" ]
  grep -qF -- '- [-] **Shot.**' "$p/.nightshift/punch-list.md"
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  grep -qF 'shot.png: unavailable — no browser' "$receipt"
  grep -qF 'accepted-tradeoff' "$p/.nightshift/inbox/snag-log.md" || grep -qF 'accepted-tradeoff' "$p/.nightshift/snag-log.md"
  run gate "$p"
  is_release

  p="$(new_project evidence-park)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [ ] **Shot.** <!-- id: ab12 -->
  - Evidence: the screen `shot.png` unavailable: park
EOF
  run ns_evidence_unavailable "$p" "Shot." "no browser"
  [ "$output" = "park" ]
  run ns_evidence_unavailable "$p" "Shot." "no browser"
  [ "$output" = "park" ]
  lot="$p/.nightshift/inbox/parking-lot.md"
  [ -f "$lot" ] || lot="$p/.nightshift/parking-lot.md"
  [ "$(grep -cF 'Evidence for Shot. could not be produced' "$lot")" -eq 1 ]
  grep -qF 'leave the item open and keep working' "$lot"
  grep -qF -- '- [ ] **Shot.**' "$p/.nightshift/punch-list.md"

  p="$(new_project evidence-note)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [ ] **Shot.** <!-- id: ab12 -->
  - Evidence: the screen `shot.png` unavailable: note
EOF
  run ns_evidence_unavailable "$p" "Shot." "no browser"
  [ "$output" = "note" ]
  grep -qF -- '- [x] **Shot.**' "$p/.nightshift/punch-list.md"
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  grep -qF 'shot.png: unavailable — no browser' "$receipt"
  run ns_evidence_hold "$p" "$p/.nightshift/punch-list.md"
  [ -z "$output" ]
}

@test "PowerShell hold, park, and note match" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh is not installed'
  fi
  p="$(new_project evidence-ps-unavail)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items

- [ ] **Shot.** <!-- id: ab12 -->
  - Evidence: the screen `shot.png` unavailable: hold
EOF
  run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Invoke-NSEvidenceUnavailable -Workspace '$p' -Label 'Shot.' -Reason 'no browser'"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'hold' || { printf '%s\n' "$output"; return 1; }
  grep -qF -- '- [-] **Shot.**' "$p/.nightshift/punch-list.md"
}

@test "a kind in a configured folder is found on a PATH with neither python3 nor jq" {
  bin="$(build_toolset_bin evidence-no-parser bash sh sed tr sort grep cut awk cat mktemp uname \
    date rm mv cp ln printf head tail wc find test dirname basename cksum env true false mkdir ls)"
  p="$(new_project evidence-configured)"
  printf '2\n' >"$p/.nightshift/state-version"
  folder="$BATS_TEST_TMPDIR/configured-kinds"
  mkdir -p "$folder"
  cat >"$folder/shots.md" <<'KIND'
# Shots — owner kind

## When it applies

Items with screens.

## Evidence lines

- Evidence: one shot

## How to generate

Take it.

## How to verify

Open it.

## Never

No secrets.
KIND
  jq --arg a "$folder" '.receipts.evidence.kindsPaths = [$a]' \
    "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  run env -i PATH="$bin" HOME="$HOME" XDG_CONFIG_HOME="$XDG_CONFIG_HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash -c '. "$1"; . "$2"; ns_evidence_kind_file "$3" shots' _ "$LIB" "$CHECK" "$p"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  [ "$output" = "$folder/shots.md" ]
}

@test "a receipt with a Database changes section and no database.md is missing evidence on both runtimes" {
  p="$(new_project evidence-database)"
  punch="$p/.nightshift/punch-list.md"
  write_item "$p" 'none check: block'
  receipt="$(ns_receipt_path "$p" "Shot." ab12)"
  mkdir -p "${receipt%/*}"
  printf '# Shot.\n\n## Verification\n\nRan it.\n\n## Database changes\n\n![Database changes](./x/database.svg)\n' >"$receipt"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ "$output" = "missing database.md" ]
  if command -v pwsh >/dev/null 2>&1; then
    run pwsh -NoProfile -Command "Import-Module '$MOD' -Force -DisableNameChecking; . '$PS1'; Get-NSEvidenceProblems '$p' '$punch' 'Shot.'"
    [ "$output" = "missing database.md" ] || { printf '%s\n' "$output"; return 1; }
  fi

  mkdir -p "${receipt%.md}"
  printf '| Database | Table | Change | Column | Type | Detail | References |\n' >"${receipt%.md}/database.md"
  run ns_evidence_problems "$p" "$punch" "Shot."
  [ -z "$output" ]
}
