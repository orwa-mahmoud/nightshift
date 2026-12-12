#!/usr/bin/env bats
# The three policy files: their schemas, the helper's verbs, and the lifecycle around them.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
SP="$ROOT/plugins/nightshift/runtime/shift-policy.sh"
LIB="$ROOT/plugins/nightshift/lib/lib.sh"
SCHEMAS="$ROOT/plugins/nightshift/config/schemas/v1"
VALIDATOR="$BATS_TEST_DIRNAME/helpers/validate-json-schema.py"

sp() {
  local p="$1"
  shift
  bash "$SP" --project "$p" "$@"
}

# A project with rules but no armed marker: composition writes before the clock starts.
# Every category starts denied, the owner who guards them, so an allowance has a deny to lift.
unarmed() {
  local p
  p="$(new_guarded_project "${1:-policy}")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '%s' "$p"
}

policy_json() { # [extra top-level JSON, without the leading comma]
  printf '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T02:30:00Z",'
  printf '"source":"composition","deadlineEpoch":null,"verificationLevel":"final",'
  printf '"toolingPolicy":"existing-tools"%s}\n' "${1:+,$1}"
}

write_policy() { # <project> [extra JSON]
  policy_json "${2:-}" >"$1/.nightshift/shift-policy.json"
}

@test "both new schemas are draft-07 and closed to unknown fields" {
  for s in shift-policy shift-defaults; do
    jq -e '.["$schema"] == "http://json-schema.org/draft-07/schema#"' "$SCHEMAS/$s.json" >/dev/null
    jq -e '.type == "object" and .additionalProperties == false' "$SCHEMAS/$s.json" >/dev/null
    jq -e '.properties.schemaVersion.enum == [1]' "$SCHEMAS/$s.json" >/dev/null
  done
  jq -e '.required == ["schemaVersion","shiftId","createdAt","source","verificationLevel","toolingPolicy"]' \
    "$SCHEMAS/shift-policy.json" >/dev/null
  jq -e '.properties.allowances.items.properties.category.enum
         == ["sudo","containers","global-packages","daemons","external-services"]' \
    "$SCHEMAS/shift-policy.json" >/dev/null
  # The remembered choices never carry elevation: that is the whole point of the file.
  jq -e '.properties | has("allowances") | not' "$SCHEMAS/shift-defaults.json" >/dev/null
  jq -e '.properties | has("elevation") | not' "$SCHEMAS/shift-defaults.json" >/dev/null
}

@test "a written policy and the remembered defaults validate against their schemas" {
  p="$(unarmed sp-valid)"
  write_policy "$p" '"allowances":[{"category":"containers","scope":"category","provenance":"one-shift"}]'
  run sp "$p" set --from-json "$p/.nightshift/shift-policy.json"
  [ "$status" -eq 0 ]
  python3 "$VALIDATOR" "$SCHEMAS/shift-policy.json" "$p/.nightshift/shift-policy.json"
  # The remembered choices live in the shift block of the owner file, so that is what has to
  # validate — and the whole file still does, not just the block that changed.
  sp "$p" defaults-set --verificationProfile strict --hours 8 >/dev/null
  python3 "$VALIDATOR" \
    "$BATS_TEST_DIRNAME/../plugins/nightshift/config/nightshift-rules.schema.json" \
    "$p/.nightshift/rules.json"
  [ "$(jq -r '.shift.verificationProfile' "$p/.nightshift/rules.json")" = strict ]
  [ "$(jq -r '.shift.hours' "$p/.nightshift/rules.json")" = 8 ]
  [ ! -f "$p/.nightshift/shift-defaults.json" ]
}

@test "get prints an empty object and exits 3 when there is no policy yet" {
  p="$(unarmed sp-absent)"
  run sp "$p" get
  [ "$status" -eq 3 ]
  [ "$output" = '{}' ]
}

@test "set round-trips through get as compact canonical JSON" {
  p="$(unarmed sp-round)"
  policy_json >"$p/candidate.json"
  run sp "$p" set --from-json "$p/candidate.json"
  [ "$status" -eq 0 ]
  run sp "$p" get
  [ "$status" -eq 0 ]
  # Everything the candidate stated comes back exactly as it was written. What the snapshot adds
  # is what the shift needs fixed: the scope this session runs under, and the owner preferences
  # tonight was composed with.
  [ "$(printf '%s' "$output" | jq -cS 'del(.launchScope, .launchProvenance, .shift, .recovery, .handoff, .archive, .receipts, .catalogs, .workers, .contractDigest, .itemsDigest)')" \
    = "$(jq -caS . "$p/candidate.json")" ]
  # And the contract as it stood at arming, so the gate can tell later whether it moved.
  printf '%s' "$output" | jq -e '
    (.contractDigest | type) == "string" and (.contractDigest | test("^[0-9a-f]{64}$"))
    and (.itemsDigest | type) == "string" and (.itemsDigest | test("^[0-9a-f]{64}$"))' >/dev/null

  # The scope, so a revival can reproduce it rather than reach for a broader one.
  printf '%s' "$output" | jq -e 'has("launchScope") and has("launchProvenance")' >/dev/null
  printf '%s' "$output" | jq -e '.launchProvenance | IN("observed", "unavailable")' >/dev/null
  # And every preference block, complete: the owner's value where their file states one and the
  # shipped default where it does not, so the frozen block answers on its own.
  printf '%s' "$output" | jq -e '
    (.receipts | has("enabled") and has("progressMode") and has("progressMinutes"))
    and (.archive | has("root") and has("layout") and has("automatic"))
    and (.handoff | has("view") and has("sections") and has("enabled"))
    and (.recovery | has("launchScope"))
    and (.shift | has("verificationProfile") and has("hours"))
    and (.workers.helper | has("host") and has("model") and has("effort") and has("fallback"))
    and (.workers.coordinator | has("model") and has("fallback"))
    and (.workers.reviewer | has("model") and has("effort"))' >/dev/null
  # The file on disk stays readable for the owner who opens it.
  grep -q '"shiftId": "9f2c40ab77e51d63"' "$p/.nightshift/shift-policy.json"
}

@test "a policy that already states its launch scope is written exactly as the owner wrote it" {
  p="$(unarmed sp-launch-explicit)"
  policy_json | jq '.launchScope = "read-only" | .launchProvenance = "observed"' \
    >"$p/candidate.json"
  run sp "$p" set --from-json "$p/candidate.json"
  [ "$status" -eq 0 ]
  run sp "$p" get
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | jq -cS 'del(.shift, .recovery, .handoff, .archive, .receipts, .catalogs, .workers, .contractDigest, .itemsDigest)')" \
    = "$(jq -caS . "$p/candidate.json")" ]
}

@test "set reads the policy from stdin" {
  p="$(unarmed sp-stdin)"
  policy_json | sp "$p" set --from-json -
  run sp "$p" get
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.source == "composition"' >/dev/null
}

@test "set writes a run's policy before the run has a run folder" {
  p="$(new_project sp-run-folder)"
  ns="$p/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/night"
  printf '# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n' >"$ns/runs/night/punch-list.md"
  [ ! -d "$ns/runs/night/run" ]
  run bash -c 'printf "%s\n" "$2" | NIGHTSHIFT_RUN=night bash "$1" --project "$3" set --from-json -' _ "$SP" "$(policy_json)" "$p"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  [ -f "$ns/runs/night/run/shift-policy.json" ]
}

@test "every schema violation is refused with exit 2 naming the field" {
  p="$(unarmed sp-bad)"
  check() { # <field-name-expected-in-message> <json>
    printf '%s\n' "$2" >"$p/bad.json"
    run sp "$p" set --from-json "$p/bad.json"
    [ "$status" -eq 2 ] || { echo "expected exit 2 for $1, got $status"; return 1; }
    printf '%s\n' "$output" | grep -qF "$1" || { echo "message did not name $1: $output"; return 1; }
    [ ! -e "$p/.nightshift/shift-policy.json" ] || { echo "wrote a refused policy"; return 1; }
  }
  check schemaVersion '{"schemaVersion":2,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add"}'
  check shiftId '{"schemaVersion":1,"shiftId":"nope","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add"}'
  check verificationLevel '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"loud","toolingPolicy":"auto-add"}'
  check toolingPolicy '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"whatever"}'
  check source '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"somewhere","verificationLevel":"final","toolingPolicy":"auto-add"}'
  check deadlineEpoch '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","deadlineEpoch":"tonight","verificationLevel":"final","toolingPolicy":"auto-add"}'
  check createdAt '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add"}'
  check budgets '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","budgets":{"tokens":-4}}'
  check gatesDigest '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","gatesDigest":"short"}'
  check makeItSo '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","makeItSo":true}'
  check 'allowances[0].category' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"network","scope":"category","provenance":"one-shift"}]}'
  check 'allowances[0].scope' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"sudo","scope":"everything","provenance":"one-shift"}]}'
  check 'allowances[0].provenance' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"sudo","scope":"category","provenance":"the-agent"}]}'
  check 'allowances[0].plan' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"sudo","scope":"exact-plan","provenance":"one-shift"}]}'
  check 'allowances[0].plan.digest' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"sudo","scope":"exact-plan","provenance":"one-shift","plan":{"commands":["sudo id"],"workTarget":"/w","digest":"nope"}}]}'
  check 'allowances[0].plan.commands' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{"category":"sudo","scope":"exact-plan","provenance":"one-shift","plan":{"commands":[],"workTarget":"/w","digest":"3b1c9a5e77d0426f8a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071"}}]}'
  # Every refusal the allowance and plan checks make, one malformed field at a time.
  head='{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":['
  allow='"category":"sudo","scope":"exact-plan","provenance":"one-shift"'
  digest=3b1c9a5e77d0426f8a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071
  plan="\"commands\":[\"sudo id\"],\"workTarget\":\"/w\",\"digest\":\"$digest\""
  check 'allowances[0] must be an object' "$head\"sudo\"]}"
  check 'allowances[0] has an unknown field: reason' "$head{\"category\":\"sudo\",\"scope\":\"category\",\"provenance\":\"one-shift\",\"reason\":\"x\"}]}"
  check 'allowances[0].plan has an unknown field: extra' "$head{$allow,\"plan\":{$plan,\"extra\":1}}]}"
  check 'allowances[0].plan.workTarget' "$head{$allow,\"plan\":{\"commands\":[\"sudo id\"],\"workTarget\":7,\"digest\":\"$digest\"}}]}"
  check 'allowances[0].plan.workTarget' "$head{$allow,\"plan\":{\"commands\":[\"sudo id\"],\"workTarget\":\"\",\"digest\":\"$digest\"}}]}"
  check 'allowances[0].plan.expiry' "$head{$allow,\"plan\":{$plan,\"expiry\":\"tomorrow\"}}]}"
  check 'allowances[0].plan.writeSurface' "$head{$allow,\"plan\":{$plan,\"writeSurface\":{\"a\":1}}}]}"
  check 'allowances[0].plan.writeSurface' "$head{$allow,\"plan\":{$plan,\"writeSurface\":[1]}}]}"
  check 'allowances[0].plan.commands' "$head{$allow,\"plan\":{\"commands\":[\"\"],\"workTarget\":\"/w\",\"digest\":\"$digest\"}}]}"
  check 'allowances[0].plan.commands' "$head{$allow,\"plan\":{\"commands\":\"sudo id\",\"workTarget\":\"/w\",\"digest\":\"$digest\"}}]}"
}

@test "a plan with a write surface and a timestamp with an offset are accepted on both runtimes" {
  p="$(unarmed sp-surface)"
  digest=3b1c9a5e77d0426f8a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071
  printf '%s\n' "{\"schemaVersion\":1,\"shiftId\":\"9f2c40ab77e51d63\",\"createdAt\":\"2026-11-27T22:08:00+04:00\",\"source\":\"composition\",\"verificationLevel\":\"final\",\"toolingPolicy\":\"auto-add\",\"allowances\":[{\"category\":\"sudo\",\"scope\":\"exact-plan\",\"provenance\":\"one-shift\",\"plan\":{\"commands\":[\"sudo id\"],\"workTarget\":\"/w\",\"digest\":\"$digest\",\"writeSurface\":[\"/etc/hosts\"]}}]}" \
    >"$p/good.json"
  run sp "$p" set --from-json "$p/good.json"
  [ "$status" -eq 0 ] || { echo "bash refused: $output"; return 1; }
  rm -f "$p/.nightshift/shift-policy.json"
  command -v pwsh >/dev/null 2>&1 || return 0
  run pwsh -NoProfile -NonInteractive -File "$ROOT/plugins/nightshift/runtime/windows/shift-policy.ps1" \
    -Project "$p" -Command set -FromJson "$p/good.json"
  [ "$status" -eq 0 ] || { echo "Windows refused: $output"; return 1; }
}

@test "the evidence settings have their defaults, are fixed per shift, shown by Status, and a bad value is named" {
  p="$(unarmed sp-evidence)"
  # The shipped rules carry the block with the diagram on and the rest off, and the view says so.
  run sp "$p" resolve --table
  printf '%s\n' "$output" | grep -qxF 'receipts.evidence.architecture=on (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'receipts.evidence.default= (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'receipts.evidence.fileMap=off (rules, permanent)'
  # Start freezes the block as the owner's file holds it, one level down.
  [ "$(bash -c '. "$1"; ns_policy_freeze_pref "$2" receipts' _ "$LIB" "$p" | jq -c .evidence)" = \
    '{"architecture":"on","check":"off","default":"","fileMap":"off","review":"off","unavailable":""}' ]
  # One shift turns the file map on. Status shows it, and the snapshot validates.
  write_policy "$p" '"receipts":{"evidence":{"fileMap":"on"}}'
  run sp "$p" set --from-json "$p/.nightshift/shift-policy.json"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  python3 "$VALIDATOR" "$SCHEMAS/shift-policy.json" "$p/.nightshift/shift-policy.json"
  run bash "$ROOT/plugins/nightshift/runtime/status.sh" --project "$p"
  printf '%s\n' "$output" | grep -qF 'receipts.evidence.fileMap=on (one-shift, shift)' || { printf '%s\n' "$output"; return 1; }
  # Once that shift's policy is filed away, the next shift reads the rules default again.
  rm -f "$p/.nightshift/shift-policy.json"
  run sp "$p" resolve --table
  printf '%s\n' "$output" | grep -qxF 'receipts.evidence.fileMap=off (rules, permanent)'
  # A value outside off and on is refused with the key named, by the helper and by the schema.
  write_policy "$p" '"receipts":{"evidence":{"fileMap":"maybe"}}'
  mv "$p/.nightshift/shift-policy.json" "$p/bad.json"
  run sp "$p" set --from-json "$p/bad.json"
  [ "$status" -eq 2 ]
  [[ "$output" == *'receipts.evidence.fileMap'* ]] || { printf '%s\n' "$output"; return 1; }
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  run python3 "$VALIDATOR" "$SCHEMAS/shift-policy.json" "$p/bad.json"
  [ "$status" -ne 0 ]
  [[ "$output" == *'fileMap'* ]] || { printf '%s\n' "$output"; return 1; }
  # The same in the owner's rules file: Doctor names it, and so does the rules schema.
  jq '.receipts.evidence.architecture = "sometimes"' "$p/.nightshift/rules.json" >"$p/rules.next"
  mv "$p/rules.next" "$p/.nightshift/rules.json"
  run bash "$ROOT/plugins/nightshift/runtime/doctor.sh" --project "$p"
  [[ "$output" == *'rules.json receipts.evidence.architecture is "sometimes"; it must be off or on'* ]] || { printf '%s\n' "$output"; return 1; }
  run python3 "$VALIDATOR" "$ROOT/plugins/nightshift/config/nightshift-rules.schema.json" "$p/.nightshift/rules.json"
  [ "$status" -ne 0 ]
  [[ "$output" == *'architecture'* ]] || { printf '%s\n' "$output"; return 1; }
}

@test "a policy that is not JSON, or not an object, is refused without touching the file" {
  p="$(unarmed sp-nonjson)"
  printf '{ truncated\n' >"$p/bad.json"
  run sp "$p" set --from-json "$p/bad.json"
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'not JSON'
  printf '[1,2,3]\n' >"$p/bad.json"
  run sp "$p" set --from-json "$p/bad.json"
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'not a JSON object'
}

@test "set and defaults-set are refused while the shift is armed" {
  p="$(new_project sp-armed)"
  [ -f "$p/.nightshift/.shift-armed" ]
  policy_json >"$p/candidate.json"
  run sp "$p" set --from-json "$p/candidate.json"
  [ "$status" -eq 4 ]
  printf '%s\n' "$output" | grep -qF 'while the shift is armed'
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  run sp "$p" defaults-set --hours 3
  [ "$status" -eq 4 ]
  [ ! -e "$p/.nightshift/shift-defaults.json" ]
}

@test "defaults-get answers with built-ins when the file is absent or malformed" {
  p="$(unarmed sp-def)"
  run sp "$p" defaults-get
  [ "$status" -eq 0 ]
  [ "$output" = '{"execution":"run-direct","hours":null,"schemaVersion":1,"toolingPolicy":"auto-add","updatedAt":null,"verificationProfile":"fast"}' ]
  printf '{ truncated\n' >"$p/.nightshift/shift-defaults.json"
  run sp "$p" defaults-get
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.verificationProfile == "fast" and .toolingPolicy == "auto-add"' >/dev/null
  printf '{"schemaVersion":1,"toolingPolicy":"nonsense"}\n' >"$p/.nightshift/shift-defaults.json"
  run sp "$p" defaults-get
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.toolingPolicy == "auto-add"' >/dev/null
}

@test "defaults-set remembers one field at a time and refuses an unknown value" {
  p="$(unarmed sp-defset)"
  sp "$p" defaults-set --toolingPolicy auto-add >/dev/null
  sp "$p" defaults-set --execution run-direct >/dev/null
  run sp "$p" defaults-get
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.toolingPolicy == "auto-add" and .execution == "run-direct"' >/dev/null
  run sp "$p" defaults-set --verificationProfile thorough
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF verificationProfile
  run sp "$p" defaults-set --hours later
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF hours
}

# The four remembered choices are fields of the shift block, not the block. Writing them
# replaces none of the rest: isolation, the worktree settings, a budget, or a key this
# version has never heard of.
@test "defaults-set and migrate keep every other key in the shift block" {
  p="$(unarmed sp-keep)"
  jq '
    .shift.isolation = "worktree"
    | .shift.prepare = "printf ready"
    | .shift.copyIn = [".env.test"]
    | .shift.itemBudget = "soft 30m / 1M tokens, hard 45m / 2M tokens"
    | .shift.worktreeRoot = ".nightshift/custom-trees"
    | .shift.futureKnob = "kept"
  ' "$p/.nightshift/rules.json" >"$p/rules.tmp"
  mv "$p/rules.tmp" "$p/.nightshift/rules.json"
  kept="$(jq -cS '.shift | {isolation, prepare, copyIn, itemBudget, worktreeRoot, futureKnob}' \
    "$p/.nightshift/rules.json")"
  run sp "$p" defaults-set --verificationProfile strict --hours 8 --execution run-direct \
    --toolingPolicy auto-add
  [ "$status" -eq 0 ]
  [ "$(jq -cS '.shift | {isolation, prepare, copyIn, itemBudget, worktreeRoot, futureKnob}' \
    "$p/.nightshift/rules.json")" = "$kept" ]
  jq -e '
    .shift.verificationProfile == "strict"
    and .shift.hours == 8
    and .shift.execution == "run-direct"
    and .shift.toolingPolicy == "auto-add"
  ' "$p/.nightshift/rules.json" >/dev/null

  m="$(unarmed sp-keep-mig)"
  jq '
    .shift |= del(.verificationProfile, .hours, .execution, .toolingPolicy)
    | .shift.isolation = "worktree"
    | .shift.prepare = "printf ready"
    | .shift.copyIn = [".env.test"]
    | .shift.itemBudget = "soft 30m / 1M tokens, hard 45m / 2M tokens"
    | .shift.worktreeRoot = ".nightshift/custom-trees"
    | .shift.futureKnob = "kept"
  ' "$m/.nightshift/rules.json" >"$m/rules.tmp"
  mv "$m/rules.tmp" "$m/.nightshift/rules.json"
  kept="$(jq -cS '.shift | {isolation, prepare, copyIn, itemBudget, worktreeRoot, futureKnob}' \
    "$m/.nightshift/rules.json")"
  printf '%s\n' \
    '{"schemaVersion":1,"verificationProfile":"strict","hours":6,"toolingPolicy":"review-missing","execution":"review-first","updatedAt":"2026-09-05T10:42:17Z"}' \
    >"$m/.nightshift/shift-defaults.json"
  run sp "$m" migrate
  [ "$status" -eq 0 ]
  [ "$(jq -cS '.shift | {isolation, prepare, copyIn, itemBudget, worktreeRoot, futureKnob}' \
    "$m/.nightshift/rules.json")" = "$kept" ]
  jq -e '
    .shift.verificationProfile == "strict"
    and .shift.hours == 6
    and .shift.execution == "review-first"
    and .shift.toolingPolicy == "review-missing"
  ' "$m/.nightshift/rules.json" >/dev/null

  q="$(unarmed sp-noshift)"
  jq 'del(.shift)' "$q/.nightshift/rules.json" >"$q/rules.tmp"
  mv "$q/rules.tmp" "$q/.nightshift/rules.json"
  run sp "$q" defaults-set --hours 4
  [ "$status" -eq 0 ]
  jq -e '.shift.hours == 4 and .shift.verificationProfile == "fast"' \
    "$q/.nightshift/rules.json" >/dev/null
}

@test "archive files the snapshot into the shift's folder at its live path, and get goes quiet" {
  p="$(unarmed sp-archive)"
  policy_json >"$p/candidate.json"
  sp "$p" set --from-json "$p/candidate.json" >/dev/null
  run sp "$p" archive
  [ "$status" -eq 0 ]
  dated="$(cd -P "$p" && pwd)/.nightshift/archive/$(date '+%Y-%m-%d')/shift-policy.json"
  [ "$output" = "$dated" ]
  [ -f "$dated" ]
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  jq -e '.shiftId == "9f2c40ab77e51d63"' "$dated" >/dev/null
  run sp "$p" archive
  [ "$status" -eq 3 ]
  printf '%s\n' "$output" | grep -qF 'no shift-policy.json to archive'
}

@test "resolve prints the frozen view in JSON and as a table" {
  p="$(unarmed sp-resolve)"
  write_policy "$p" '"allowances":[{"category":"containers","scope":"category","provenance":"one-shift"}]'
  run sp "$p" resolve --json
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '
    .schemaVersion == 1
    and (.settings | keys | length) > 0
    and (.settings | to_entries | all(.value | has("value") and has("source") and has("expiry")))
    and .settings["elevation.containers"] == {value: "allow", source: "one-shift", expiry: "shift"}
    and .settings.verificationLevel.source == "one-shift"
  ' >/dev/null
  [ "$output" = "$(printf '%s' "$output" | jq -caS .)" ]
  keys="$(printf '%s' "$output" | jq -r '.settings | keys[]')"
  run sp "$p" resolve
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.schemaVersion == 1' >/dev/null
  run sp "$p" resolve --table
  [ "$status" -eq 0 ]
  # The two renderings are one view: a setting in the JSON is a line in the table and the reverse,
  # so neither can grow a row the other does not have.
  [ "$(printf '%s\n' "$output" | sed 's/=.*//')" = "$keys" ]
  printf '%s\n' "$output" | grep -qxF 'elevation.containers=allow (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'elevation.sudo=deny (rules, permanent)'
  [ "$(printf '%s\n' "$output" | LC_ALL=C sort)" = "$output" ]
}

@test "the resolver survives with python3 and no jq, byte for byte" {
  bin="$(build_toolset_bin no-jq bash sh sed tr sort grep cut awk cat python3 mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname)"
  p="$(unarmed sp-nojq)"
  write_policy "$p" '"allowances":[{"category":"daemons","scope":"category","provenance":"rules"}]'
  jq_out="$(sp "$p" resolve --json)"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$SP" --project "$p" resolve --json
  [ "$status" -eq 0 ]
  [ "$output" = "$jq_out" ]
}

# The snapshot is where tonight's deadline, verification level and elevation allowances live.
# None of that may quietly stop applying because a host has no jq and no python3, so the same
# bounded reader that reads the rules file reads this one too.
@test "without jq and without python3 the answer is the same one" {
  bin="$(build_toolset_bin no-json bash sh sed tr sort grep cut awk cat mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname)"
  [ ! -e "$bin/jq" ]
  [ ! -e "$bin/python3" ]
  p="$(unarmed sp-noparser)"
  write_policy "$p"
  for verb in get resolve defaults-get; do
    with="$(bash "$SP" --project "$p" "$verb")" || { echo "$verb failed with a parser"; return 1; }
    run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
      bash "$SP" --project "$p" "$verb"
    [ "$status" -eq 0 ] || { echo "$verb exited $status: $output"; return 1; }
    [ "$output" = "$with" ] || { echo "$verb drifted without a parser"; return 1; }
  done
}

@test "a snapshot written without a parser is the one a parser reads back" {
  bin="$(build_toolset_bin no-json-write bash sh sed tr sort grep cut awk cat mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname)"
  p="$(unarmed sp-noparser-write)"
  policy_json >"$BATS_TEST_TMPDIR/candidate.json"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$SP" --project "$p" set --from-json "$BATS_TEST_TMPDIR/candidate.json"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ -f "$p/.nightshift/shift-policy.json" ]
  # A parser reads the file back and agrees about every field.
  run bash "$SP" --project "$p" get
  [ "$status" -eq 0 ]
  printf '%s' "$output" | jq -e '.schemaVersion == 1' >/dev/null
  # And the resolved view is the same whichever engine produced it.
  with="$(bash "$SP" --project "$p" resolve --table)"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$SP" --project "$p" resolve --table
  [ "$output" = "$with" ]
}

@test "an owner choice recorded for the night still applies with no parser" {
  bin="$(build_toolset_bin no-json-choice bash sh sed tr sort grep cut awk cat mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname)"
  p="$(unarmed sp-noparser-choice)"
  # A one-shift allowance and a non-default level, exactly as composition would record them.
  jq -n '{schemaVersion: 1, shiftId: "9f2c40ab77e51d63", createdAt: "2026-09-02T00:00:00Z",
          source: "composition", deadlineEpoch: 1788000000, verificationLevel: "per-item",
          toolingPolicy: "auto-add",
          allowances: [{category: "containers", scope: "category", provenance: "one-shift"}]}' \
    >"$p/.nightshift/shift-policy.json"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$SP" --project "$p" resolve --table
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'verificationLevel=per-item (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'toolingPolicy=auto-add (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'deadlineEpoch=1788000000 (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'elevation.containers=allow (one-shift, shift)'
  # The allowance the owner granted is honoured, and the ones they did not are still denied.
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash -c '. "$1"; ns_policy_allowed "$2" containers "docker run alpine"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash -c '. "$1"; ns_policy_allowed "$2" daemons "systemctl start x"' _ "$LIB" "$p"
  [ "$status" -eq 1 ]
}

@test "a host with no reader at all says what is missing and stops" {
  bin="$(build_toolset_bin no-reader bash sh sed tr sort grep cut cat mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname)"
  [ ! -e "$bin/awk" ]
  p="$(unarmed sp-noreader)"
  write_policy "$p"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$SP" --project "$p" get
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'no JSON reader on this host'
}

@test "the helper writes nothing outside .nightshift/" {
  w="$(new_workspace sp-scope)"
  rm -f "$w/.nightshift/.shift-armed"
  printf 'sentinel\n' >"$w/repo/keep-me.txt"
  before="$(find "$w" \( -path "$w/.nightshift" -o -path "$w/.nightshift/*" \) -prune -o -print | LC_ALL=C sort)"
  policy_json >"$BATS_TEST_TMPDIR/candidate.json"
  sp "$w" set --from-json "$BATS_TEST_TMPDIR/candidate.json" >/dev/null
  sp "$w" defaults-set --hours 6 >/dev/null
  sp "$w" resolve >/dev/null
  sp "$w" archive >/dev/null
  after="$(find "$w" \( -path "$w/.nightshift" -o -path "$w/.nightshift/*" \) -prune -o -print | LC_ALL=C sort)"
  [ "$before" = "$after" ]
  [ ! -e "$w/.nightshift/shift-policy.json.tmp" ]
}

@test "the library functions answer directly, without the helper" {
  p="$(unarmed sp-lib)"
  write_policy "$p" '"deadlineEpoch":1800000000,"allowances":[{"category":"sudo","scope":"category","provenance":"rules"}]'
  run bash -c '. "$1"; ns_policy_deadline_epoch "$2"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 1800000000 ]
  run bash -c '. "$1"; ns_policy_shift_id "$2"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 9f2c40ab77e51d63 ]
  run bash -c '. "$1"; ns_policy_allowed "$2" sudo "sudo id"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  run bash -c '. "$1"; ns_policy_allowed "$2" daemons "systemctl start x"' _ "$LIB" "$p"
  [ "$status" -eq 1 ]
  run bash -c '. "$1"; ns_policy_elevation_pattern "$2" containers' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  printf '%s' "$output" | grep -qF 'docker-compose'
}

@test "an owner pattern in rules.json replaces the shipped one for that category only" {
  p="$(unarmed sp-pattern)"
  jq '.elevation.containers.pattern = "(^|[[:space:]])lima([[:space:]]|$)"' \
    "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash -c '. "$1"; ns_policy_elevation_pattern "$2" containers' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = '(^|[[:space:]])lima([[:space:]]|$)' ]
  run bash -c '. "$1"; ns_policy_elevation_pattern "$2" sudo' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  printf '%s' "$output" | grep -qF 'd[o]as'
}

@test "the batch pattern accessor answers exactly as five single calls do" {
  p="$(unarmed sp-batch)"
  rules="$p/.nightshift/rules.json"
  batch="$BATS_TEST_TMPDIR/batch"
  singles="$BATS_TEST_TMPDIR/singles"

  every_single() { # one line per category, built the slow way
    bash -c '
      . "$1"
      for c in sudo containers global-packages daemons external-services; do
        printf "%s\t%s\n" "$c" "$(ns_policy_elevation_pattern "$2" "$c")"
      done
    ' _ "$LIB" "$1"
  }
  agree() { # <label> [PATH override]
    if [ -n "${2:-}" ]; then
      env -i PATH="$2" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
        bash -c '. "$1"; ns_policy_elevation_patterns "$2"' _ "$LIB" "$p" >"$batch"
      env -i PATH="$2" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
        bash -c '
          . "$1"
          for c in sudo containers global-packages daemons external-services; do
            printf "%s\t%s\n" "$c" "$(ns_policy_elevation_pattern "$2" "$c")"
          done
        ' _ "$LIB" "$p" >"$singles"
    else
      bash -c '. "$1"; ns_policy_elevation_patterns "$2"' _ "$LIB" "$p" >"$batch"
      every_single "$p" >"$singles"
    fi
    cmp "$batch" "$singles" || { echo "batch and single calls differ: $1"; return 1; }
    [ "$(wc -l <"$batch" | tr -d ' ')" -eq 5 ] || { echo "expected five lines: $1"; return 1; }
  }

  # The shipped template.
  agree template
  cut -f1 <"$batch" >"$BATS_TEST_TMPDIR/order"
  printf 'sudo\ncontainers\nglobal-packages\ndaemons\nexternal-services\n' \
    >"$BATS_TEST_TMPDIR/want-order"
  cmp "$BATS_TEST_TMPDIR/order" "$BATS_TEST_TMPDIR/want-order"
  grep -qxF "sudo$(printf '\t')$(jq -r '.elevation.sudo.pattern' "$rules")" "$batch"

  # An owner pattern for one category, the shipped pattern for the rest.
  jq '.elevation.containers.pattern = "(^|[[:space:]])lima([[:space:]]|$)"' "$rules" >"$p/next"
  mv "$p/next" "$rules"
  agree "owner override"
  grep -qxF "containers$(printf '\t')(^|[[:space:]])lima([[:space:]]|\$)" "$batch"

  # A pattern grep -E will not accept comes back verbatim from both, for the caller to judge.
  jq '.elevation.daemons.pattern = "systemctl("' "$rules" >"$p/next"
  mv "$p/next" "$rules"
  agree "invalid pattern"
  grep -qxF "daemons$(printf '\t')systemctl(" "$batch"

  # No elevation object, an unreadable file, and no file at all all fall back the same way.
  jq 'del(.elevation)' "$rules" >"$p/next"
  mv "$p/next" "$rules"
  agree "no elevation object"
  shipped="$(cat "$batch")"
  printf '{ truncated\n' >"$rules"
  agree "malformed rules"
  [ "$(cat "$batch")" = "$shipped" ]
  rm -f "$rules"
  agree "no rules file"
  [ "$(cat "$batch")" = "$shipped" ]

  # And the same on a PATH with python3 but no jq.
  cp "$RULES_TEMPLATE" "$rules"
  bin="$(build_toolset_bin batch-nojq bash sh sed tr sort grep cut awk cat python3 mktemp uname \
    date rm mv cp ln printf head tail wc find test dirname cmp)"
  agree "python3 backend" "$bin"
}

@test "resolve names a rules file the runtime cannot load, and exits 5 on both runtimes" {
  p="$(unarmed resolve-broken)"
  jq '.notifyCommand = null' "$p/.nightshift/rules.json" >"$p/rules.tmp"
  mv "$p/rules.tmp" "$p/.nightshift/rules.json"
  run bash "$SP" --project "$p" resolve --table
  [ "$status" -eq 5 ]
  printf '%s' "$output" | grep -qF 'rules.json cannot be loaded: unknown type'
  if command -v pwsh >/dev/null 2>&1; then
    printf '{not json' >"$p/.nightshift/rules.json"
    run pwsh -NoProfile -File "$ROOT/plugins/nightshift/runtime/windows/shift-policy.ps1" -Project "$p" -Command resolve -Table
    [ "$status" -eq 5 ]
    printf '%s' "$output" | grep -qF 'rules.json cannot be loaded'
  fi
}
