load helpers

SCHED="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/schedule.sh"

setup() {
  P="$BATS_TEST_TMPDIR/proj"
  mkdir -p "$P/.nightshift"
  printf '## Items\n- [ ] **1. real work.**\n' >"$P/.nightshift/punch-list.md"
  printf 'artifact\n' >"$P/.nightshift/work-mode"
  export XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/xdg"
  mkdir -p "$XDG_CONFIG_HOME"
}

@test "add writes a project schedule and show reads it back" {
  run "$SCHED" --project "$P" add --id abcd --name "Morning quality" --cadence daily --time 04:05 \
    --prompt "Review open pull requests" --skill review --host cursor --model grok --effort high
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^added schedule abcd$'
  printf '%s\n' "$output" | grep -q '^when: daily at 04:05$'
  printf '%s\n' "$output" | grep -q '^prompt: Review open pull requests$'
  printf '%s\n' "$output" | grep -q '^overlap: skip$'
  printf '%s\n' "$output" | grep -q '^missed: run$'
  printf '%s\n' "$output" | grep -q '^skill: review$'
  file="$P/.nightshift/schedules/morning-quality-abcd.md"
  [ -f "$file" ]
  [ ! -L "$file" ]
  grep -q '^cadence: daily$' "$file"
  grep -q '^time: 04:05$' "$file"
  grep -q '^scope: project$' "$file"
  grep -q '^kind: prompt$' "$file"
  run "$SCHED" --project "$P" show abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^schedule abcd$'
  printf '%s\n' "$output" | grep -q '^runs: none$'
}

@test "a person-wide schedule lives in the per-user folder" {
  run "$SCHED" --project "$P" add --scope person --id k2ab --name Standup --cadence weekly \
    --weekdays fri,mon --time 09:00 --plan "Quality week" --projects "$P,/other" --missed skip
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^scope: person$'
  printf '%s\n' "$output" | grep -q '^weekdays: mon,fri$'
  printf '%s\n' "$output" | grep -q '^when: weekly on mon,fri at 09:00$'
  printf '%s\n' "$output" | grep -q '^plan: Quality week$'
  printf '%s\n' "$output" | grep -q "^projects: $P,/other$"
  file="$XDG_CONFIG_HOME/nightshift/schedules/standup-k2ab.md"
  [ -f "$file" ]
  [ ! -e "$P/.nightshift/schedules/standup-k2ab.md" ]
  run "$SCHED" --project "$P" show k2ab
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^scope: person$'
}

@test "list reads project and person schedules" {
  run "$SCHED" --project "$P" add --id abcd --name Morning --cadence daily --time 04:05 --prompt hello
  [ "$status" -eq 0 ]
  run "$SCHED" --project "$P" add --scope person --id k2ab --name Standup --cadence hours --every 2 --plan Sweep
  [ "$status" -eq 0 ]
  run "$SCHED" --project "$P" list
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^project	abcd	Morning	active	daily at 04:05$'
  printf '%s\n' "$output" | grep -q '^person	k2ab	Standup	active	every 2 hours$'
  run "$SCHED" --project "$P" list --scope project
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^project	abcd	'
  ! printf '%s\n' "$output" | grep -q '^person	' || false
}

@test "change pause resume and remove round-trip" {
  run "$SCHED" --project "$P" add --id abcd --name Morning --cadence daily --time 04:05 --prompt hello
  [ "$status" -eq 0 ]
  run "$SCHED" --project "$P" change abcd --time 05:15 --name "Morning review" --overlap queue
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^updated schedule abcd$'
  printf '%s\n' "$output" | grep -q '^when: daily at 05:15$'
  printf '%s\n' "$output" | grep -q '^name: Morning review$'
  [ -f "$P/.nightshift/schedules/morning-review-abcd.md" ]
  [ ! -e "$P/.nightshift/schedules/morning-abcd.md" ]
  run "$SCHED" --project "$P" pause abcd --until 2026-12-31
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^status: paused$'
  printf '%s\n' "$output" | grep -q '^until: 2026-12-31$'
  run "$SCHED" --project "$P" resume abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^status: active$'
  ! printf '%s\n' "$output" | grep -q '^until:' || false
  run "$SCHED" --project "$P" remove abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^removed schedule abcd$'
  [ ! -e "$P/.nightshift/schedules/morning-review-abcd.md" ]
  run "$SCHED" --project "$P" show abcd
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'no schedule abcd'
}

@test "a run record is written and read with its schedule" {
  run "$SCHED" --project "$P" add --id abcd --name Morning --cadence daily --time 04:05 --prompt hello
  [ "$status" -eq 0 ]
  run "$SCHED" --project "$P" add --schedule abcd --id mnop --outcome missed \
    --started 2026-12-06T00:00:00Z --minutes 0 --tokens 12 --session sess-1 --shift run-9
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^added run mnop$'
  printf '%s\n' "$output" | grep -q '^outcome: missed$'
  printf '%s\n' "$output" | grep -q '^schedule: abcd$'
  [ -f "$P/.nightshift/schedules/runs/abcd/mnop.md" ]
  run "$SCHED" --project "$P" show abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^mnop	missed	2026-12-06T00:00:00Z	$'
  run "$SCHED" --project "$P" list --schedule abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^mnop	missed	2026-12-06T00:00:00Z	$'
  run "$SCHED" --project "$P" show --run mnop
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^run mnop$'
  printf '%s\n' "$output" | grep -q '^tokens: 12$'
  run "$SCHED" --project "$P" change --run mnop --ended 2026-12-06T00:10:00Z --outcome done --minutes 9
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^outcome: done$'
  printf '%s\n' "$output" | grep -q '^ended: 2026-12-06T00:10:00Z$'
  printf '%s\n' "$output" | grep -q '^minutes: 9$'
  run "$SCHED" --project "$P" remove --run mnop
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^removed run mnop$'
  run "$SCHED" --project "$P" show abcd
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^runs: none$'
}

@test "a person-wide run is stored beside that schedule" {
  run "$SCHED" --project "$P" add --scope person --id k2ab --name Standup --cadence once \
    --date 2026-12-25 --time 08:00 --prompt "once"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^when: once on 2026-12-25 at 08:00$'
  run "$SCHED" --project "$P" add --schedule k2ab --outcome stopped --started 2026-12-25T04:00:00Z --note "closed"
  [ "$status" -eq 0 ]
  id="$(printf '%s\n' "$output" | awk '/^added run / { print $3; exit }')"
  [ -n "$id" ]
  [ -f "$XDG_CONFIG_HOME/nightshift/schedules/runs/k2ab/$id.md" ]
  run "$SCHED" --project "$P" show --run "$id"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^note: closed$'
  printf '%s\n' "$output" | grep -q '^outcome: stopped$'
}

@test "interval monthly and context records keep the contract" {
  run "$SCHED" --project "$P" add --id abcd --name Tick --cadence minutes --every 1 \
    --prompt "$(printf 'line one\nline two')" --context "the repo" --limit 30 --timezone America/New_York
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^when: every 1 minute$'
  printf '%s\n' "$output" | grep -q '^timezone: America/New_York$'
  printf '%s\n' "$output" | grep -q '^limit: 30$'
  printf '%s\n' "$output" | grep -q '^context: the repo$'
  printf '%s\n' "$output" | grep -q '^line two$'
  run "$SCHED" --project "$P" add --scope person --id k2ab --name Bills --cadence monthly --monthday 31 \
    --time 18:00 --plan Close --overlap queue
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^when: monthly on 31 at 18:00$'
  printf '%s\n' "$output" | grep -q '^overlap: queue$'
}

@test "bad records are refused and nothing is written" {
  run "$SCHED" --project "$P" add --name Tick --cadence minutes --every 0 --prompt hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q -- '--every needs a whole number'
  [ ! -d "$P/.nightshift/schedules" ]
  run "$SCHED" --project "$P" add --name Tick --cadence daily --time 04:05 --prompt hello --projects "$P"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'only for a person-wide schedule'
  run "$SCHED" --project "$P" add --name Tick --cadence once --date 2026-02-31 --prompt hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q -- '--date needs a real'
  run "$SCHED" --project "$P" add --name Tick --cadence weekly --time 04:05 --prompt hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'needs --time and --weekdays'
  run "$SCHED" --project "$BATS_TEST_TMPDIR" add --name Tick --cadence daily --time 04:05 --prompt hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q '/nightshift:setup'
}

@test "record verbs do not touch a system scheduler and --at is unchanged" {
  marker="$BATS_TEST_TMPDIR/scheduler-touched"
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  for c in launchctl crontab systemctl schtasks; do
    cat >"$BATS_TEST_TMPDIR/bin/$c" <<EOF
#!/bin/sh
echo touched >>"$marker"
exit 0
EOF
    chmod +x "$BATS_TEST_TMPDIR/bin/$c"
  done
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" add --id abcd --name Morning \
    --cadence daily --time 04:05 --prompt hello
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" list
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" show abcd
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" change abcd --time 06:00
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" pause abcd
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" resume abcd
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" add --schedule abcd --outcome missed \
    --started 2026-12-06T00:00:00Z
  [ "$status" -eq 0 ]
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" "$SCHED" --project "$P" remove abcd
  [ "$status" -eq 0 ]
  [ ! -e "$marker" ]
  run "$SCHED" --project "$P" --at 04:05
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '/nightshift:start'
  printf '%s\n' "$output" | grep -qE 'launchctl load|crontab'
  ! printf '%s\n' "$output" | grep -q 'added schedule' || false
}
