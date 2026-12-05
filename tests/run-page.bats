#!/usr/bin/env bats
# A run's overview page: the same facts for a running, a stopped and a filed run, and links that resolve inside .nightshift/.

load helpers

setup_file() { seed_project_fixture standard; }

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
ARCHIVE_SH="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/archive-receipts.sh"
LAYOUT="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/state-layout.tsv"
GITIGNORE="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/nightshift/references/templates/gitignore.txt"
RUN=export-csv-3f9a
OUTSIDE=ns-run-page-outside

# write_page <ns> <run> — write that run's overview.
write_page() {
  env NIGHTSHIFT_RUN="$2" bash -c 'set -u; . "$1"; ns_run_page_write "$2"' _ "$LIB" "$1"
}

# shown <epoch> — the local time the page prints for that epoch.
shown() { bash -c '. "$1"; ns_local_time "$2"' _ "$LIB" "$1"; }

# page_links <page> <ns> — every markdown link resolves to a regular file inside the state directory.
page_links() {
  local page="$1" ns="$2" dir target parent base resolved real_ns real_parent n=0
  [ -f "$page" ] && [ ! -L "$page" ]
  [ -s "$page" ]
  ! grep -q $'\r' "$page" || false
  dir="$(cd "$(dirname "$page")" && pwd)"
  real_ns="$(cd -P "$ns" && pwd -P)"
  while IFS= read -r target || [ -n "$target" ]; do
    [ -n "$target" ] || continue
    n=$((n + 1))
    case "$target" in
      /* | '~'* | *' '* | *'('* | *')'* | *\\* | *:*)
        echo "link cannot be followed: $target"
        return 1
        ;;
    esac
    parent="$(dirname "$target")"
    base="$(basename "$target")"
    resolved="$(cd "$dir" && cd "$parent" && pwd)/$base" || {
      echo "link does not resolve: $target"
      return 1
    }
    [ -f "$resolved" ] && [ ! -L "$resolved" ] || {
      echo "link is not a regular file: $target"
      return 1
    }
    real_parent="$(cd -P "$(dirname "$resolved")" && pwd -P)"
    case "$real_parent/" in
      "$real_ns"/*) ;;
      *)
        echo "link leaves .nightshift/: $target"
        return 1
        ;;
    esac
  done <<EOF
$(awk '
  {
    s = $0
    while (match(s, /\]\([^)]+\)/)) {
      print substr(s, RSTART + 2, RLENGTH - 3)
      s = substr(s, RSTART + RLENGTH)
    }
  }
' "$page")
EOF
  [ "$n" -gt 0 ]
}

# overview_project <mode> — a layout-3 project whose run is ready for that mode. Echoes the project path.
overview_project() {
  local mode="$1" p ns d dot b1=' ' b2=x b3='-'
  p="$(new_project "page-$mode")"
  ns="$p/.nightshift"
  rm -f "$ns/.shift-armed"
  printf '3\n' >"$ns/state-version"
  d="$ns/runs/$RUN"
  mkdir -p "$d/run/usage" "$d/receipts" "$d/inbox" "$ns/staging/records"
  dot=$' \302\267 '
  case "$mode" in
    filed) b1=x; b2=x; b3=x ;;
  esac
  if [ "$mode" = created ]; then
    printf '%s\n' '# Punch List - Export CSV' '' '## Items' '' \
      '- [ ] **1. Write the exporter.** <!-- id: ab12 -->' >"$d/punch-list.md"
  else
    printf '%s\n' '# Punch List - Export CSV' '' '## Items' '' \
      "- [$b1] **1. Write the exporter.** <!-- id: ab12 -->" \
      "- [$b2] **2. Keep | drop.** <!-- id: cd34 -->" \
      "- [$b3] **3. Stopped one.** <!-- id: ef56 -->" >"$d/punch-list.md"
  fi
  printf '%s\n' '# 2. Keep | drop.' '' 'done.' >"$d/receipts/01-keep-drop-cd34.md"
  printf '%s\n' '# 3. Stopped one.' '' 'done.' >"$d/receipts/03-stopped-one-ef56.md"
  printf '%s\n' '# Receipts' >"$d/receipts/README.md"
  printf '%s\n' '# Morning' >"$d/receipts/morning-2026-12-05-abc.md"
  printf '%s\n' '- a finding' >"$d/inbox/snag-log.md"
  printf '%s\n' '- keep the old format' "- drop the column${dot}answered: no" >"$d/inbox/parking-lot.md"
  if [ "$mode" = outside ]; then
    printf '%s\n' "/tmp/$OUTSIDE" >"$d/run/branch"
  else
    printf '%s\n' 'feature/export' >"$d/run/branch"
  fi
  printf '%s\n' "- started${dot}owner${dot}then${dot}run $RUN" >"$ns/staging/records/export-csv.md"
  case "$mode" in
    created)
      rm -f "$d/run/usage/marks.tsv"
      printf '%s\n' '{"createdAt":"2026-09-02T00:00:00Z"}' >"$d/run/shift-policy.json"
      : >"$d/run/.shift-armed"
      ;;
    running | outside)
      printf '1700000000\tarm\n' >"$d/run/usage/marks.tsv"
      : >"$d/run/.shift-armed"
      ;;
    stopped)
      printf '1700000000\tarm\n' >"$d/run/usage/marks.tsv"
      printf 'endedAt=1700003600\n' >"$d/run/.ended"
      : >"$d/STOP"
      ;;
    filed)
      printf '1700000000\tarm\n' >"$d/run/usage/marks.tsv"
      printf 'endedAt=1700003600\n' >"$d/run/.ended"
      ;;
  esac
  printf '%s' "$p"
}

@test "the layout names the run page and the shipped ignore list keeps it" {
  grep -qxF 'run-page	3	runs/*/README.md	file' "$LAYOUT"
  grep -qxF '!/runs/*/README.md' "$GITIGNORE"
}

@test "a running run's page names the run and its links resolve" {
  p="$(overview_project running)"
  ns="$p/.nightshift"
  page="$ns/runs/$RUN/README.md"
  write_page "$ns" "$RUN"
  page_links "$page" "$ns"
  start_shown="$(shown 1700000000)"
  end_shown="$(shown 1700003600)"
  grep -F 'Export CSV' "$page" >/dev/null
  grep -F 'armed' "$page" >/dev/null
  grep -F "$start_shown" "$page" >/dev/null
  ! grep -F "$end_shown" "$page" || false
  grep -F 'feature/export' "$page" >/dev/null
  grep -F 'receipts/01-keep-drop-cd34.md' "$page" >/dev/null
  grep -F 'receipts/03-stopped-one-ef56.md' "$page" >/dev/null
  grep -F 'receipts/README.md' "$page" >/dev/null
  grep -F 'inbox/parking-lot.md' "$page" >/dev/null
  grep -F 'inbox/snag-log.md' "$page" >/dev/null
  grep -F 'receipts/morning-2026-12-05-abc.md' "$page" >/dev/null
  grep -F '../../staging/records/export-csv.md' "$page" >/dev/null
  ! grep -F 'drop the column' "$page" || false
  ! grep -F "$OUTSIDE" "$page" || false
}

@test "a stopped run's page names the stop and the end, and its links resolve" {
  p="$(overview_project stopped)"
  ns="$p/.nightshift"
  page="$ns/runs/$RUN/README.md"
  write_page "$ns" "$RUN"
  page_links "$page" "$ns"
  grep -F 'stopped' "$page" >/dev/null
  ! grep -F 'armed' "$page" || false
  grep -F "$(shown 1700000000)" "$page" >/dev/null
  grep -F "$(shown 1700003600)" "$page" >/dev/null
  grep -F 'feature/export' "$page" >/dev/null
  grep -F 'receipts/01-keep-drop-cd34.md' "$page" >/dev/null
}

@test "a filed run's page keeps its items and its links resolve from the archive" {
  p="$(overview_project filed)"
  ns="$p/.nightshift"
  run env -u NIGHTSHIFT_RUN bash "$ARCHIVE_SH" --project "$p" --date 2026-12-05 --run "$RUN"
  page=""
  n=0
  if [ -d "$ns/archive" ]; then
    while IFS= read -r f; do
      case "$f" in
        */runs/$RUN/README.md) page="$f"; n=$((n + 1)) ;;
      esac
    done <<EOF
$(find "$ns/archive" -type f -name README.md 2>/dev/null || true)
EOF
  fi
  if [ "$status" -ne 0 ] || [ "$n" -ne 1 ]; then
    printf '%s\n' "$output"
    find "$ns/archive" -type f 2>/dev/null
    return 1
  fi
  page_links "$page" "$ns"
  grep -F 'ended' "$page" >/dev/null
  grep -F "$(shown 1700000000)" "$page" >/dev/null
  grep -F "$(shown 1700003600)" "$page" >/dev/null
  grep -F 'receipts/01-keep-drop-cd34.md' "$page" >/dev/null
  grep -F 'inbox/parking-lot.md' "$page" >/dev/null
  grep -F '../../../../staging/records/export-csv.md' "$page" >/dev/null
  ! grep -F "$OUTSIDE" "$page" || false
  [ ! -d "$ns/runs/$RUN" ]
}

@test "a page shows the branch the run recorded" {
  p="$(overview_project outside)"
  ns="$p/.nightshift"
  page="$ns/runs/$RUN/README.md"
  write_page "$ns" "$RUN"
  page_links "$page" "$ns"
  grep -F 'receipts/01-keep-drop-cd34.md' "$page" >/dev/null
  grep -F "/tmp/$OUTSIDE" "$page" >/dev/null
  ! grep -F 'feature/export' "$page" || false
}

@test "a start with no usage mark is the policy createdAt" {
  p="$(overview_project created)"
  ns="$p/.nightshift"
  page="$ns/runs/$RUN/README.md"
  stamp='2026-09-02T00:00:00Z'
  epoch="$(date -j -u -f '%Y-%m-%dT%H:%M:%SZ' "$stamp" +%s 2>/dev/null || date -u -d "$stamp" +%s)"
  write_page "$ns" "$RUN"
  page_links "$page" "$ns"
  grep -F "$(shown "$epoch")" "$page" >/dev/null
  ! grep -F "$(shown 1700000000)" "$page" || false
}

@test "a helper run gets no page" {
  p="$(new_project page-helper)"
  ns="$p/.nightshift"
  h="$RUN-helper-ab12"
  rm -f "$ns/.shift-armed"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/$RUN/run" "$ns/runs/$h/run"
  printf 'parent=%s\nitem=ab12\n' "$RUN" >"$ns/runs/$h/run/helper"
  printf '%s\n' '# Punch List - Export CSV' '' '## Items' '' \
    '- [ ] **1. Write the exporter.** <!-- id: ab12 -->' >"$ns/runs/$RUN/punch-list.md"
  write_page "$ns" "$h"
  [ ! -e "$ns/runs/$h/README.md" ]
  [ ! -e "$ns/runs/$RUN/README.md" ]
  write_page "$ns" "$RUN"
  [ -f "$ns/runs/$RUN/README.md" ]
  [ ! -L "$ns/runs/$RUN/README.md" ]
  [ ! -e "$ns/runs/$h/README.md" ]
}

@test "an overview that is a symlink is left untouched" {
  p="$(overview_project running)"
  ns="$p/.nightshift"
  d="$ns/runs/$RUN"
  ln -s missing-target "$d/README.md"
  write_page "$ns" "$RUN"
  [ -L "$d/README.md" ]
  [ ! -e "$d/missing-target" ]
}

@test "several runs and none named get no page, and the named run does" {
  p="$(new_project page-two)"
  ns="$p/.nightshift"
  rm -f "$ns/.shift-armed"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/alpha" "$ns/runs/beta"
  printf '%s\n' '# Punch List - Alpha' '' '## Items' '' \
    '- [ ] **1. Write the exporter.** <!-- id: ab12 -->' >"$ns/runs/alpha/punch-list.md"
  printf '%s\n' '# Punch List - Beta' '' '## Items' '' \
    '- [ ] **1. Write the exporter.** <!-- id: ab12 -->' >"$ns/runs/beta/punch-list.md"
  env -u NIGHTSHIFT_RUN bash -c 'set -u; . "$1"; ns_run_page_write "$2"' _ "$LIB" "$ns"
  [ ! -e "$ns/runs/alpha/README.md" ]
  [ ! -e "$ns/runs/beta/README.md" ]
  [ ! -e "$ns/runs/.unnamed/README.md" ]
  write_page "$ns" alpha
  [ -f "$ns/runs/alpha/README.md" ]
  grep -F 'Alpha' "$ns/runs/alpha/README.md" >/dev/null
  [ ! -e "$ns/runs/beta/README.md" ]
}

@test "a layout that keeps one shift has no run page" {
  p="$(new_project page-v2)"
  ns="$p/.nightshift"
  rm -f "$ns/.shift-armed"
  printf '2\n' >"$ns/state-version"
  printf '%s\n' '# Punch List - Export CSV' '' '## Items' '' \
    '- [ ] **1. Write the exporter.** <!-- id: ab12 -->' >"$ns/punch-list.md"
  env -u NIGHTSHIFT_RUN bash -c 'set -u; . "$1"; ns_run_page_write "$2"' _ "$LIB" "$ns"
  [ ! -d "$ns/runs" ]
  [ ! -e "$ns/README.md" ]
}

@test "rewriting the receipts index rewrites the run page" {
  p="$(overview_project running)"
  ns="$p/.nightshift"
  d="$ns/runs/$RUN"
  # Every listed item has its receipt, so the index can be written.
  printf '%s\n' '# Punch List - Export CSV' '' '## Items' '' \
    '- [x] **2. Keep the drop.** <!-- id: cd34 -->' >"$d/punch-list.md"
  printf '%s\n' '# 2. Keep the drop.' '' 'done.' >"$d/receipts/01-keep-drop-cd34.md"
  env NIGHTSHIFT_RUN="$RUN" bash -c 'set -u; . "$1"; ns_receipts_write_index "$2"' _ "$LIB" "$p"
  [ -f "$d/receipts/README.md" ]
  [ -f "$d/README.md" ]
  page_links "$d/README.md" "$ns"
  grep -F 'receipts/README.md' "$d/README.md" >/dev/null
}

@test "an index with nothing left to list leaves that link off the page" {
  p="$(new_project page-remaining)"
  ns="$p/.nightshift"
  d="$ns/runs/$RUN"
  rm -f "$ns/.shift-armed"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$d/receipts" "$d/inbox"
  printf '%s\n' '# Punch List - Export CSV' '' '## Items' >"$d/punch-list.md"
  printf '%s\n' '# Receipts' >"$d/receipts/README.md"
  printf '%s\n' '- keep the old format' >"$d/inbox/parking-lot.md"
  env NIGHTSHIFT_RUN="$RUN" bash -c 'set -u; . "$1"; ns_receipts_write_index "$2" remaining' _ "$LIB" "$p"
  [ ! -e "$d/receipts/README.md" ]
  [ -f "$d/README.md" ]
  page_links "$d/README.md" "$ns"
  ! grep -F 'receipts/README.md' "$d/README.md" || false
  grep -F 'inbox/parking-lot.md' "$d/README.md" >/dev/null
}
