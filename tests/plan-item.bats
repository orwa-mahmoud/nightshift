#!/usr/bin/env bats
# Move or copy one item from one plan into another. The item's lines stay as they were, a failed
# write leaves that item in the source plan, and both runtimes write the same files.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
RUNTIME="$PLUGIN/runtime"

# site <name> — a layout with plan files, and no shift armed.
site() {
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '2\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/staging/plans" "$p/.nightshift/run"
  printf '%s' "$p"
}

# site3 <name> — a layout that keeps one punch list per run. The run `live` has a folder and is
# not armed until the test says so.
site3() {
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/staging/plans" "$p/.nightshift/run" "$p/.nightshift/runs/live/run"
  printf '%s' "$p"
}

plans_dir() { printf '%s/.nightshift/staging/plans' "$1"; }

alpha_original() {
  cat <<'EOF'
# Punch List - Alpha

## Contract

Keep the contract.

## Gates

- `make test`

## Items

- [ ] **1. Keep this.** <!-- id: aa11 -->
  - Verify: stays in alpha

- [ ] **2. Move this.** <!-- id: bb22 -->
  - Verify: the flag writes the plan
  - Commit: `feat: move`

- [x] **3. Done already.** <!-- id: cc33 -->

## Notes

Leave this note.
EOF
}

alpha_after() {
  cat <<'EOF'
# Punch List - Alpha

## Contract

Keep the contract.

## Gates

- `make test`

## Items

- [ ] **1. Keep this.** <!-- id: aa11 -->
  - Verify: stays in alpha

- [x] **3. Done already.** <!-- id: cc33 -->

## Notes

Leave this note.
EOF
}

beta_original() {
  cat <<'EOF'
# Punch List - Beta

## Contract

Other contract.

## Gates

- `make lint`

## Items

- [ ] **1. Already waiting.** <!-- id: dd44 -->
  - Verify: stays in beta

## Notes

Beta note.
EOF
}

beta_after() {
  cat <<'EOF'
# Punch List - Beta

## Contract

Other contract.

## Gates

- `make lint`

## Items

- [ ] **1. Already waiting.** <!-- id: dd44 -->
  - Verify: stays in beta

- [ ] **2. Move this.** <!-- id: bb22 -->
  - Verify: the flag writes the plan
  - Commit: `feat: move`

## Notes

Beta note.
EOF
}

write_plans() {
  local dir
  dir="$(plans_dir "$1")"
  alpha_original >"$dir/alpha.md"
  beta_original >"$dir/beta.md"
}

# item_block <file> <id> — the checkbox line that carries the id, and the lines under it, up to
# the next top-level box or heading. The blank line before the next one is not part of the block.
item_block() {
  awk -v id="$2" '
    function hit(s) { return s ~ ("<!--[[:space:]]*id:[[:space:]]*" id "[[:space:]]*-->") }
    {
      line = $0
      sub(/\r$/, "", line)
      if (!on) {
        if (line ~ /^- \[[ xX-]\]/ && hit(line)) { on = 1; print }
        next
      }
      if (line ~ /^- \[[ xX-]\]/ || line ~ /^## / || (line !~ /^[[:space:]]/ && line != "")) exit
      if (line == "") { hold = hold $0 "\n"; next }
      printf "%s", hold
      hold = ""
      print
    }
  ' "$1"
}

@test "a moved item is in the target plan and gone from the source, byte for byte" {
  p="$(site plan-item-move)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta
  [ "$status" -eq 0 ]
  alpha_after >"$BATS_TEST_TMPDIR/alpha-after.md"
  beta_after >"$BATS_TEST_TMPDIR/beta-after.md"
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-after.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-after.md"
  item_block "$BATS_TEST_TMPDIR/alpha-before.md" bb22 >"$BATS_TEST_TMPDIR/want-block"
  item_block "$dir/beta.md" bb22 >"$BATS_TEST_TMPDIR/got-block"
  cmp -s "$BATS_TEST_TMPDIR/want-block" "$BATS_TEST_TMPDIR/got-block"
  [ -s "$BATS_TEST_TMPDIR/got-block" ]
  grep -q 'id: bb22' "$dir/beta.md"
  ! grep -q 'id: bb22' "$dir/alpha.md" || false
}

@test "a copied item stays in the source plan and lands in the target with a new id" {
  p="$(site plan-item-copy)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta --copy
  [ "$status" -eq 0 ]
  alpha_original >"$BATS_TEST_TMPDIR/alpha-original.md"
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-original.md"
  id="$(awk '/Move this/ { if (match($0, /id: [a-z][a-z0-9][a-z0-9][a-z0-9]/)) print substr($0, RSTART + 4, 4) }' "$dir/beta.md")"
  [ -n "$id" ]
  printf '%s\n' "$id" | grep -q '^[a-z][a-z0-9][a-z0-9][a-z0-9]$'
  case "$id" in
    aa11 | bb22 | cc33 | dd44) false ;;
  esac
  beta_after | sed "s/id: bb22/id: $id/" >"$BATS_TEST_TMPDIR/beta-copy.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-copy.md"
  grep -q 'id: bb22' "$dir/alpha.md"
  ! grep -q 'id: bb22' "$dir/beta.md" || false
  ! grep -q "id: $id" "$dir/alpha.md" || false
}

@test "a failed write leaves the item in the source plan" {
  p="$(site plan-item-fail)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cp "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  chmod 555 "$dir"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta
  code="$status"
  chmod 755 "$dir"
  [ "$code" -eq 1 ]
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  grep -q 'id: bb22' "$dir/alpha.md"
}

@test "a move that already landed in the target only takes the item out of the source" {
  p="$(site plan-item-retry)"
  dir="$(plans_dir "$p")"
  alpha_original >"$dir/alpha.md"
  beta_after >"$dir/beta.md"
  cp "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta
  [ "$status" -eq 0 ]
  alpha_after >"$BATS_TEST_TMPDIR/alpha-after.md"
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-after.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
}

@test "a ticked item stays in its plan" {
  p="$(site plan-item-ticked)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cp "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" cc33 --from Alpha --to Beta
  [ "$status" -eq 2 ]
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
}

@test "a target that already has the same id with different text is left unchanged" {
  p="$(site plan-item-clash)"
  dir="$(plans_dir "$p")"
  alpha_original >"$dir/alpha.md"
  cat >"$dir/beta.md" <<'EOF'
# Punch List - Beta

## Items

- [ ] **9. Other words.** <!-- id: bb22 -->

## Notes
EOF
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cp "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta
  [ "$status" -eq 2 ]
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
}

@test "a live run's punch list is left alone when no plan file is waiting" {
  p="$(site3 plan-item-live)"
  list="$p/.nightshift/runs/live/punch-list.md"
  cat >"$list" <<'EOF'
# Punch List - Live one

## Items

- [ ] **2. Move this.** <!-- id: bb22 -->
  - Verify: stays on the run

LIVE BODY
EOF
  : >"$p/.nightshift/runs/live/run/.shift-armed"
  cp "$list" "$BATS_TEST_TMPDIR/live-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from "Live one" --to Beta
  [ "$status" -eq 2 ]
  cmp -s "$list" "$BATS_TEST_TMPDIR/live-before.md"
  [ ! -e "$p/.nightshift/staging/plans/live-one.md" ]
  [ ! -e "$p/.nightshift/staging/plans/beta.md" ]
}

@test "a waiting plan is moved while a live run keeps a punch list of the same name" {
  p="$(site3 plan-item-alongside)"
  write_plans "$p"
  list="$p/.nightshift/runs/live/punch-list.md"
  printf '%s\n' '# Punch List - Alpha' '' 'LIVE BODY' >"$list"
  : >"$p/.nightshift/runs/live/run/.shift-armed"
  cp "$list" "$BATS_TEST_TMPDIR/live-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to Beta
  [ "$status" -eq 0 ]
  cmp -s "$list" "$BATS_TEST_TMPDIR/live-before.md"
  alpha_after >"$BATS_TEST_TMPDIR/alpha-after.md"
  beta_after >"$BATS_TEST_TMPDIR/beta-after.md"
  cmp -s "$(plans_dir "$p")/alpha.md" "$BATS_TEST_TMPDIR/alpha-after.md"
  cmp -s "$(plans_dir "$p")/beta.md" "$BATS_TEST_TMPDIR/beta-after.md"
  grep -q 'LIVE BODY' "$list"
}

@test "a plan that does not exist yet is created and receives the item" {
  p="$(site plan-item-create)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to "Gamma work"
  [ "$status" -eq 0 ]
  alpha_after >"$BATS_TEST_TMPDIR/alpha-after.md"
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-after.md"
  item_block "$BATS_TEST_TMPDIR/alpha-before.md" bb22 >"$BATS_TEST_TMPDIR/want-block"
  item_block "$dir/gamma-work.md" bb22 >"$BATS_TEST_TMPDIR/got-block"
  cmp -s "$BATS_TEST_TMPDIR/want-block" "$BATS_TEST_TMPDIR/got-block"
  [ -s "$BATS_TEST_TMPDIR/got-block" ]
}

@test "the same plan is refused, and a missing plan creates nothing" {
  p="$(site plan-item-same)"
  dir="$(plans_dir "$p")"
  write_plans "$p"
  cp "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cp "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Alpha --to alpha
  [ "$status" -eq 2 ]
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  run bash "$RUNTIME/plan-item.sh" --project "$p" bb22 --from Nowhere --to Beta
  [ "$status" -eq 2 ]
  [ ! -e "$dir/nowhere.md" ]
  cmp -s "$dir/beta.md" "$BATS_TEST_TMPDIR/beta-before.md"
  cmp -s "$dir/alpha.md" "$BATS_TEST_TMPDIR/alpha-before.md"
}

@test "both runtimes move an item into the same bytes" {
  command -v pwsh >/dev/null || skip 'pwsh is not installed'
  b="$(site plan-item-bash-move)"
  w="$(site plan-item-pwsh-move)"
  write_plans "$b"
  write_plans "$w"
  bash "$RUNTIME/plan-item.sh" --project "$b" bb22 --from Alpha --to Beta
  pwsh -NoProfile -File "$RUNTIME/windows/plan-item.ps1" -Project "$w" -Id bb22 -From Alpha -To Beta
  cmp -s "$(plans_dir "$b")/alpha.md" "$(plans_dir "$w")/alpha.md"
  cmp -s "$(plans_dir "$b")/beta.md" "$(plans_dir "$w")/beta.md"
}

@test "both runtimes copy an item into the same bytes" {
  command -v pwsh >/dev/null || skip 'pwsh is not installed'
  b="$(site plan-item-bash-copy)"
  w="$(site plan-item-pwsh-copy)"
  write_plans "$b"
  write_plans "$w"
  bash "$RUNTIME/plan-item.sh" --project "$b" bb22 --from Alpha --to Beta --copy
  pwsh -NoProfile -File "$RUNTIME/windows/plan-item.ps1" -Project "$w" -Id bb22 -From Alpha -To Beta -Copy
  cmp -s "$(plans_dir "$b")/alpha.md" "$(plans_dir "$w")/alpha.md"
  awk '{ if (/Move this/) sub(/id: [a-z0-9][a-z0-9][a-z0-9][a-z0-9]/, "id: zzzz"); print }' \
    "$(plans_dir "$b")/beta.md" >"$BATS_TEST_TMPDIR/bash-beta.md"
  awk '{ if (/Move this/) sub(/id: [a-z0-9][a-z0-9][a-z0-9][a-z0-9]/, "id: zzzz"); print }' \
    "$(plans_dir "$w")/beta.md" >"$BATS_TEST_TMPDIR/pwsh-beta.md"
  cmp -s "$BATS_TEST_TMPDIR/bash-beta.md" "$BATS_TEST_TMPDIR/pwsh-beta.md"
}
