#!/usr/bin/env bats
# The ledger, retention, the watchman launcher, scheduling and the inbox keep each run's records
# whole: concurrent writers, interrupted archives, sibling runs and reused pids lose nothing and
# report nothing that did not happen. Each ledger case runs on the POSIX runtime and, where pwsh is
# installed, on the native Windows one.

bats_require_minimum_version 1.5.0

load helpers

RT="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime"
LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
PWSH_BIN="$(command -v pwsh 2>/dev/null || true)"

record() { # <id> [ladder] [promoteBy] [locator]
  jq -nc --arg id "$1" --arg l "${2:-observed}" --arg p "${3:-}" --arg loc "${4:-src/app.js:3}" '{
    schemaVersion:1, id:$id, domain:"lint", sourceClass:"eslint", source:"eslint --version",
    scope:"src/", severity:"medium", confidence:"high", impact:"developer", status:"open",
    ladder:$l, locator:$loc, digest:"abc", firstSeen:"2026-09-01T00:00:00Z",
    lastChecked:"2026-09-01T00:00:00Z", action:"fix", host:"claude", workTarget:"/repo"
  } + (if $p == "" then {} else {promoteBy:$p} end)'
}

# ev <adapter> <project> <command> [args…] — one ledger command on that runtime.
ev() {
  local adapter="$1" project="$2" cmd="$3"
  shift 3
  if [ "$adapter" = bash ]; then
    bash "$RT/evidence.sh" --project "$project" "$cmd" "$@"
    return
  fi
  local args=() rec="" raw=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --record) rec="$2"; shift 2 ;;
      --raw) raw="$2"; shift 2 ;;
      *) args+=("$1"); shift ;;
    esac
  done
  "$PWSH_BIN" -NoProfile -NonInteractive -File "$RT/windows/evidence.ps1" -Project "$project" "$cmd" \
    -Record "$rec" -Raw "$raw" ${args[@]+"${args[@]}"}
}

adapters() {
  printf 'bash\n'
  [ -z "$PWSH_BIN" ] || printf 'pwsh\n'
}

ledger_of() { find "$1/.nightshift" -name findings.jsonl -path '*evidence*' | head -1; }

@test "concurrent appends keep every record they acknowledge" {
  for a in $(adapters); do
    p="$(new_project "concurrent-$a")"
    ev "$a" "$p" init >/dev/null
    pids=()
    for i in 1 2 3 4 5 6; do
      ev "$a" "$p" append --record "$(record "c$i")" >/dev/null 2>&1 &
      pids+=("$!")
    done
    ok=0
    for pid in "${pids[@]}"; do wait "$pid" && ok=$((ok + 1)); done
    [ "$ok" -eq 6 ] || { echo "$a acknowledged $ok of 6"; return 1; }
    stored="$(jq -r .id "$(ledger_of "$p")" | sort -u | wc -l | tr -d ' ')"
    [ "$stored" -eq 6 ] || { echo "$a stored $stored of 6"; return 1; }
  done
}

@test "a raw attachment's digest is the digest of the file saved" {
  for a in $(adapters); do
    p="$(new_project "digest-$a")"
    ev "$a" "$p" append --record "$(record review)" --raw hello >/dev/null
    raw="$(find "$p/.nightshift" -path '*raw/review.txt')"
    recorded="$(jq -r 'select(.id == "review") | .rawDigest' "$(ledger_of "$p")")"
    [ "$recorded" = "$(shasum -a 256 <"$raw" | cut -d' ' -f1)" ] || { echo "$a digest differs"; return 1; }
  done
}

@test "append judges a promotion against the latest record, as validate does" {
  for a in $(adapters); do
    p="$(new_project "ladder-$a")"
    ev "$a" "$p" append --record "$(record dup measured prose)" >/dev/null
    ev "$a" "$p" append --record "$(record dup observed prose)" >/dev/null
    run ev "$a" "$p" append --record "$(record dup measured prose)"
    [ "$status" -eq 2 ] || { echo "$a accepted a prose promotion: $output"; return 1; }
    run ev "$a" "$p" validate
    [ "$status" -eq 0 ] || { echo "$a ledger fails validation: $output"; return 1; }
  done
}

@test "unusable storage, an unknown layout and an unnamed run are refused, not reported done" {
  for a in $(adapters); do
    p="$(new_project "dir-$a")"
    mkdir -p "$p/.nightshift/evidence/findings.jsonl"
    run ev "$a" "$p" init
    [ "$status" -eq 2 ] || { echo "$a init over a directory: $status"; return 1; }
    run ev "$a" "$p" validate
    [ "$status" -eq 2 ] || { echo "$a validate over a directory: $status"; return 1; }

    run ev "$a" "$BATS_TEST_TMPDIR/no-such-project-$a" validate
    [ "$status" -eq 1 ] || { echo "$a validate without a workspace: $status"; return 1; }

    p="$(new_project "future-$a")"
    printf '999\n' >"$p/.nightshift/state-version"
    run ev "$a" "$p" init
    [ "$status" -eq 2 ] || { echo "$a init on a newer layout: $status"; return 1; }
    [ -z "$(find "$p/.nightshift" -name findings.jsonl)" ]

    p="$(new_project "schema-$a")"
    mkdir -p "$p/.nightshift/evidence"
    printf '999\n' >"$p/.nightshift/evidence/schema-version"
    run ev "$a" "$p" append --record "$(record one)"
    [ "$status" -eq 2 ] || { echo "$a append on a newer ledger: $status"; return 1; }
    [ ! -s "$p/.nightshift/evidence/findings.jsonl" ]

    p="$(new_project "runs-$a")"
    printf '3\n' >"$p/.nightshift/state-version"
    mkdir -p "$p/.nightshift/runs/first" "$p/.nightshift/runs/second"
    run env -u NIGHTSHIFT_RUN bash -c "$(declare -f ev); RT='$RT' PWSH_BIN='$PWSH_BIN' ev '$a' '$p' init"
    [ "$status" -eq 1 ] || { echo "$a init with two runs and none named: $status"; return 1; }
    [[ "$output" == *"set NIGHTSHIFT_RUN to one of: first second"* ]] || false
    [ ! -e "$p/.nightshift/runs/.unnamed" ]
    NIGHTSHIFT_RUN=second ev "$a" "$p" init >/dev/null
    [ -f "$p/.nightshift/runs/second/run/evidence/findings.jsonl" ]
  done
}

@test "the rendered table keeps one row per record whatever a field holds" {
  for a in $(adapters); do
    p="$(new_project "render-$a")"
    ev "$a" "$p" append --record "$(record pipe observed '' $'a|b\nc')" >/dev/null
    run ev "$a" "$p" render
    [ "$status" -eq 0 ]
    row="$(printf '%s\n' "$output" | grep '^| pipe ')"
    [ "$row" = '| pipe | lint | medium | observed | open | a\|b<br>c |' ] || { echo "$a: $row"; return 1; }
  done
}

@test "an archive interrupted after filing the records, then run again, files each record once" {
  p="$(new_project archive)"
  bash "$RT/evidence.sh" --project "$p" append --record "$(record one)" >/dev/null
  bash "$RT/evidence.sh" --project "$p" append --record "$(record two)" >/dev/null
  live="$p/.nightshift/evidence/findings.jsonl"
  dest="$(bash "$RT/evidence-archive.sh" --project "$p" --shift-id s1)"
  [ "$(wc -l <"$dest" | tr -d ' ')" -eq 2 ]
  [ ! -s "$live" ]
  # The state an interruption leaves after the filed ledger gained the records, before the staged
  # copy was removed: the retry must not file them a second time.
  bash "$RT/evidence.sh" --project "$p" append --record "$(record three)" >/dev/null
  mv "$live" "$live.archiving"
  : >"$live"
  cat "$live.archiving" >>"$dest"
  bash "$RT/evidence.sh" --project "$p" append --record "$(record four)" >/dev/null
  run bash "$RT/evidence-archive.sh" --project "$p" --shift-id s1
  [ "$status" -eq 0 ]
  [ "$(jq -r .id "$dest" | tr '\n' ' ')" = 'one two three four ' ]
  [ ! -e "$live.archiving" ]
  [ ! -s "$live" ]
}

@test "retention refuses to delete while any run is armed, not only the selected one" {
  p="$(new_project retention)"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/runs/a/run" "$p/.nightshift/runs/b/run"
  : >"$p/.nightshift/runs/a/run/.shift-armed"
  jq '.retention = {archiveDays: 1, runtimeLogDays: 0}' "$p/.nightshift/rules.json" >"$p/rules.tmp"
  mv "$p/rules.tmp" "$p/.nightshift/rules.json"
  old="$p/.nightshift/archive/2026-01-01"
  mkdir -p "$old"
  printf 'x\n' >"$old/receipt.md"
  touch -t 202601010000 "$old/receipt.md" "$old"
  run env NIGHTSHIFT_RUN=b bash "$RT/retain-history.sh" --project "$p" --apply
  [ "$status" -eq 2 ]
  [[ "$output" == *"refuse to delete while the shift is armed (run a)"* ]] || false
  [ -d "$old" ]
  if [ -n "$PWSH_BIN" ]; then
    run env NIGHTSHIFT_RUN=b "$PWSH_BIN" -NoProfile -NonInteractive -File "$RT/windows/retain-history.ps1" -Project "$p" -Apply
    [ "$status" -eq 2 ]
    [ -d "$old" ]
  fi
}

@test "a watchman pid file naming another live program does not stand for a watchman" {
  p="$(cd -P "$(new_project stranger)" && pwd)"
  sleep 300 &
  stranger=$!
  printf '%s\n' "$stranger" >"$p/.nightshift/.watchman"
  run bash -c '. "$1"; ns_watchman_holder "$2"' _ "$LIB" "$p/.nightshift/.watchman"
  [ "$status" -eq 1 ]
  run env NIGHTSHIFT_WATCH=0 "$RT/start-watchman.sh" --project "$p" --host claude 3>&-
  [[ "$output" != *"already watching (pid $stranger)"* ]] || { echo "$output"; return 1; }
  kill "$stranger"
  wait "$stranger" 2>/dev/null || true
}

@test "a generated schedule starts the run selected when it was made" {
  p="$BATS_TEST_TMPDIR/sched"
  mkdir -p "$p/.nightshift/runs/alpha" "$p/.nightshift/runs/beta" "$p/.nightshift/run"
  printf '3\n' >"$p/.nightshift/state-version"
  printf 'artifact\n' >"$p/.nightshift/run/work-mode"
  run env NIGHTSHIFT_RUN=alpha "$RT/schedule.sh" --project "$p" --at 04:05 --target cron
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q "&& NIGHTSHIFT_RUN='alpha' claude -p '/nightshift:start'"
  run env -u NIGHTSHIFT_RUN "$RT/schedule.sh" --project "$p" --at 04:05 --target cron
  [ "$status" -eq 1 ]
  [[ "$output" == *"set NIGHTSHIFT_RUN to one of: alpha beta"* ]] || false
  if [ -n "$PWSH_BIN" ]; then
    run env NIGHTSHIFT_RUN=alpha "$PWSH_BIN" -NoProfile -NonInteractive -File "$RT/windows/schedule.ps1" -Project "$p" -At 04:05
    [ "$status" -eq 0 ]
    encoded="$(printf '%s\n' "$output" | sed -n 's/.*-EncodedCommand \([A-Za-z0-9+/=]*\).*/\1/p' | head -1)"
    printf '%s' "$encoded" | base64 -d | tr -d '\0' | grep -qF "\$env:NIGHTSHIFT_RUN = 'alpha'; claude"
  fi
}

@test "a message that arrives while the inbox is read is shown once, by the next read" {
  p="$(new_project inbox)"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/runs/one/run"
  export NIGHTSHIFT_RUN=one
  bash -c '. "$1"; ns_message_append "$2" Owner first' _ "$LIB" "$p/.nightshift"
  file="$(bash -c '. "$1"; ns_layout_path "$2" messages' _ "$LIB" "$p/.nightshift")"
  # tail stands in for the moment between sampling the size and reading: the owner's second
  # message lands then.
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  cat >"$BATS_TEST_TMPDIR/bin/tail" <<STUB
#!/usr/bin/env bash
if [ ! -e "$BATS_TEST_TMPDIR/sent" ]; then
  : >"$BATS_TEST_TMPDIR/sent"
  printf '\n%ssoon\n\nsecond\n' "\$NS_OWNER_HEADER" >>"$file"
fi
exec "$(command -v tail)" "\$@"
STUB
  chmod +x "$BATS_TEST_TMPDIR/bin/tail"
  header="$(bash -c '. "$1"; printf %s "$NS_MESSAGE_OWNER"' _ "$LIB")"
  first="$(PATH="$BATS_TEST_TMPDIR/bin:$PATH" NS_OWNER_HEADER="$header" bash -c '. "$1"; ns_message_unseen "$2"' _ "$LIB" "$p/.nightshift")"
  second="$(bash -c '. "$1"; ns_message_unseen "$2"' _ "$LIB" "$p/.nightshift")"
  third="$(bash -c '. "$1"; ns_message_unseen "$2"' _ "$LIB" "$p/.nightshift")"
  [[ "$first" == *first* ]] || false
  [[ "$first" != *second* ]] || { echo "first read: $first"; return 1; }
  [[ "$second" == *second* ]] || { echo "second read: $second"; return 1; }
  [ -z "$third" ]
}

@test "the test runner names a missing Bats before it starts any shard" {
  bin="$BATS_TEST_TMPDIR/nobats"
  mkdir -p "$bin"
  for t in bash env dirname mkdir rm cat seq printf; do
    ln -sf "$(command -v "$t")" "$bin/$t"
  done
  run env PATH="$bin" bash "$BATS_TEST_DIRNAME/run-parallel.sh" 2
  [ "$status" -eq 2 ]
  [ "$output" = 'run-parallel: bats is not on PATH; install bats-core (brew install bats-core, or apt-get install bats)' ]
}
