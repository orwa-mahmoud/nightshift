#!/usr/bin/env bats
# Database changes in the receipts: an item that changes a database records its facts in
# <receipt-base>/database.md, Nightshift draws the item's and the shift's database.svg from them, and
# the index shows the shift's diagram and links each receipt with the section, marking one that has
# no facts file. The start notice asks for it while the receipts follow the shipped template.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
PULSE="$PLUGIN/hooks/shared/pulse-core.sh"
PSM1="$PLUGIN/lib/Nightshift.psm1"
MISSING=' — no `database.md`, so no diagram'

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
notice() { bash -c '. "$1"; . "$2"; ns_pulse_receipts_start_line "$3" "$4"' _ "$LIB" "$PULSE" "$1" "$2"; }

# night <project> — three ticked items; the first and third changed the database.
night() {
  local r="$1/.nightshift/receipts"
  printf '## Items\n- [x] **1. Add orders.** <!-- id: aa11 -->\n- [x] **2. Tune the list.** <!-- id: bb22 -->\n- [x] **3. Add currency.** <!-- id: cc33 -->\n' \
    >"$1/.nightshift/punch-list.md"
  mkdir -p "$r"
  printf '# 1. Add orders.\n\n## Verification\n\nRan the migration.\n\n## Database changes\n\n![Database changes](./01-add-orders-aa11/database.svg)\n' >"$r/01-add-orders-aa11.md"
  printf '# 2. Tune the list.\n\n## Verification\n\nNo schema change.\n' >"$r/02-tune-the-list-bb22.md"
  printf '# 3. Add currency.\r\n\r\n## Database changes\r\n\r\n- ＋ column orders.currency\r\n' >"$r/03-add-currency-cc33.md"
}

# section <index> — the index's Database changes section, heading to end of file.
section() { sed -n '/^## Database changes$/,$p' "$1"; }

@test "the index shows the shift's database diagram and links each receipt that changed a database" {
  p="$(new_project db-index)"
  night "$p"
  printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"/>\n' >"$p/.nightshift/receipts/database.svg"
  lib ns_receipts_write_index "$p"
  [ "$(section "$p/.nightshift/receipts/README.md")" = "$(printf '%s\n' '## Database changes' '' \
    '![Database changes](./database.svg)' '' \
    "- [1. Add orders.](./01-add-orders-aa11.md)$MISSING" \
    "- [3. Add currency.](./03-add-currency-cc33.md)$MISSING")" ] || { cat "$p/.nightshift/receipts/README.md"; return 1; }
}

@test "the index lists the receipts without an image when no shift diagram was drawn, and has no section when nothing changed" {
  p="$(new_project db-index-list)"
  night "$p"
  lib ns_receipts_write_index "$p"
  [ "$(section "$p/.nightshift/receipts/README.md")" = "$(printf '%s\n' '## Database changes' '' \
    "- [1. Add orders.](./01-add-orders-aa11.md)$MISSING" \
    "- [3. Add currency.](./03-add-currency-cc33.md)$MISSING")" ] || { cat "$p/.nightshift/receipts/README.md"; return 1; }

  q="$(new_project db-index-none)"
  night "$q"
  printf '# 1. Add orders.\n\nDone.\n' >"$q/.nightshift/receipts/01-add-orders-aa11.md"
  printf '# 3. Add currency.\n\nDone.\n' >"$q/.nightshift/receipts/03-add-currency-cc33.md"
  lib ns_receipts_write_index "$q"
  ! grep -qF 'Database changes' "$q/.nightshift/receipts/README.md" || false
}

@test "the start notice asks for the database section with the shipped template, and leaves it to the owner's template" {
  p="$(new_project db-notice)"
  printf '## Items\n- [ ] **1. Add orders.** <!-- id: aa11 -->\n' >"$p/.nightshift/punch-list.md"
  line="$(notice "$p" '1. Add orders.')"
  want='if this item changes a database, write database.md in its receipt folder under .nightshift/receipts and add a Database changes section after Verification, as the database-changes guide of the nightshift skill says; Nightshift draws the diagrams from that file.'
  [[ "$line" == *"$want"* ]] || { printf '%s\n' "$line"; return 1; }
  jq '.receipts.templatePath = "notes/item.md"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  line="$(notice "$p" '1. Add orders.')"
  [[ "$line" != *'Database changes'* ]] || { printf '%s\n' "$line"; return 1; }
}

@test "PowerShell writes the same index section and start notice" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  p="$(new_project db-parity)"
  night "$p"
  printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"/>\n' >"$p/.nightshift/receipts/database.svg"
  cp -R "$p" "$BATS_TEST_TMPDIR/db-parity-ps"
  q="$BATS_TEST_TMPDIR/db-parity-ps"
  lib ns_receipts_write_index "$p"
  NS_MODULE="$PSM1" NS_WS="$q" pwsh -NoProfile -NonInteractive -Command \
    'Import-Module $env:NS_MODULE -Force -DisableNameChecking; Write-NSReceiptsIndex $env:NS_WS'
  bash_section="$(section "$p/.nightshift/receipts/README.md")"
  ps_section="$(section "$q/.nightshift/receipts/README.md")"
  [ -n "$bash_section" ]
  [ "$bash_section" = "$ps_section" ] || { echo "bash:"; echo "$bash_section"; echo "PowerShell:"; echo "$ps_section"; return 1; }
  bash_notice="$(notice "$p" '2. Tune the list.')"
  ps_notice="$(NS_MODULE="$PSM1" NS_WS="$p" pwsh -NoProfile -NonInteractive -Command \
    '[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false); Import-Module $env:NS_MODULE -Force -DisableNameChecking; Get-NSPulseDatabaseNotice $env:NS_WS')"
  [[ "$bash_notice" == *"$ps_notice."* ]] || { echo "bash: $bash_notice"; echo "PowerShell: $ps_notice"; return 1; }
}

# facts <file> <rows...> — a facts table with the given body rows.
facts() {
  local f="$1"
  shift
  mkdir -p "${f%/*}"
  { printf '| Database | Table | Change | Column | Type | Detail | References |\n| --- | --- | --- | --- | --- | --- | --- |\n'
    printf '%s\n' "$@"; } >"$f"
}

# drawn <project> — item 1 adds orders with a key to customers; item 3 adds a currency column and
# drops a column item 1 added, so the shift's diagram carries neither that column nor item 3's
# removal mark.
drawn() {
  local r="$1/.nightshift/receipts"
  night "$1"
  facts "$r/01-add-orders-aa11/database.md" \
    '| app | customers | context | | | | |' \
    '| app | customers | kept | id | bigint | primary key | |' \
    '| app | orders | new | | | | |' \
    '| app | orders | | id | bigint | | |' \
    '| app | orders | | customer_id | bigint | | customers.id |' \
    '| app | orders | | note | text | | |'
  facts "$r/03-add-currency-cc33/database.md" \
    '| app | orders | changed | | | | |' \
    '| app | orders | added | currency | text | not null | |' \
    '| app | orders | removed | note | text | | |' \
    '| app | invoices | changed | | | | |' \
    '| app | invoices | changed | total | numeric(12,2) | integer → numeric(12,2) | |'
}

@test "the index draws each item's diagram and the shift's net diagram from the facts files" {
  p="$(new_project db-drawn)"
  drawn "$p"
  r="$p/.nightshift/receipts"
  lib ns_receipts_write_index "$p"
  [ -s "$r/01-add-orders-aa11/database.svg" ]
  [ -s "$r/03-add-currency-cc33/database.svg" ]
  [ ! -e "$r/02-tune-the-list-bb22/database.svg" ]
  grep -qF 'orders</text>' "$r/database.svg"
  grep -qF '>currency</text>' "$r/database.svg"
  # The shift's diagram is net: item 1's note column, removed by item 3, is not drawn at all.
  ! grep -qF 'note' "$r/database.svg" || false
  grep -qF 'note' "$r/03-add-currency-cc33/database.svg"
  # A changed column on an existing table names the item that changed it.
  grep -qF 'item 3' "$r/database.svg"
  [ "$(section "$r/README.md")" = "$(printf '%s\n' '## Database changes' '' \
    '![Database changes](./database.svg)' '' \
    '- [1. Add orders.](./01-add-orders-aa11.md)' \
    '- [3. Add currency.](./03-add-currency-cc33.md)')" ] || { cat "$r/README.md"; return 1; }
}

@test "PowerShell draws the same diagrams, byte for byte" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  p="$(new_project db-drawn-parity)"
  drawn "$p"
  cp -R "$p" "$BATS_TEST_TMPDIR/db-drawn-ps"
  q="$BATS_TEST_TMPDIR/db-drawn-ps"
  lib ns_receipts_write_index "$p"
  NS_MODULE="$PSM1" NS_WS="$q" pwsh -NoProfile -NonInteractive -Command \
    'Import-Module $env:NS_MODULE -Force -DisableNameChecking; Write-NSReceiptsIndex $env:NS_WS'
  for f in database.svg 01-add-orders-aa11/database.svg 03-add-currency-cc33/database.svg; do
    cmp "$p/.nightshift/receipts/$f" "$q/.nightshift/receipts/$f" || return 1
  done
  [ "$(section "$p/.nightshift/receipts/README.md")" = "$(section "$q/.nightshift/receipts/README.md")" ]
}
