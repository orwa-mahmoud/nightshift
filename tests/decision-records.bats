#!/usr/bin/env bats
# The decision record kit Nightshift adds to a project. The shipped script runs here as a project
# runs it, in a scratch repository, on a python3 that sees no installed library.

load helpers

KIT="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/nightshift/references/templates/decision-records"
EXAMPLES="$BATS_TEST_DIRNAME/fixtures/decision-records"

setup() {
  REPO="$BATS_TEST_TMPDIR/repo"
  RECORDS="$REPO/docs/decisions"
  mkdir -p "$RECORDS" "$REPO/scripts" "$REPO/src/auth" "$REPO/src/billing"
  cp -R "$KIT/README.md" "$KIT/config.yml" "$KIT/_templates" "$RECORDS/"
  cp "$KIT/scripts/decisions.py" "$REPO/scripts/"
  : >"$REPO/AGENTS.md"
  : >"$REPO/src/auth/login.py"
  : >"$REPO/src/billing/invoice.py"
}

# -S leaves out every installed library, whatever this computer has, and -I the caller's settings.
bare_python() { python3 -I -S "$@"; }

decisions() { (cd "$REPO" && bare_python scripts/decisions.py "$@"); }

examples() { cp -R "$EXAMPLES/." "$RECORDS/"; }

# record <id> <status> <path it governs> [another frontmatter line]...
record() {
  local file="$RECORDS/$1.md" id="$1" status="$2" path="$3"
  shift 3
  mkdir -p "$(dirname "$file")"
  {
    printf -- '---\ntype: adr\ntitle: %s\nstatus: %s\ndate: 2026-12-29\naffects:\n  - %s\n' "$id" "$status" "$path"
    [ $# -eq 0 ] || printf '%s\n' "$@"
    printf -- '---\n\n## Decision\nText.\n'
  } >"$file"
}

# raw <id> <frontmatter with \n in it>
raw() {
  mkdir -p "$(dirname "$RECORDS/$1.md")"
  printf -- '---\n%b\n---\n\nBody.\n' "$2" >"$RECORDS/$1.md"
}

expect() { [ "$output" = "$1" ] || { printf 'expected:\n%s\ngot:\n%s\n' "$1" "$output"; return 1; }; }

# base — commits what is there as the base branch, and opens a branch for a pull request on it.
base() {
  git -C "$REPO" init -q
  git -C "$REPO" config user.email dev@example.com
  git -C "$REPO" config user.name tester
  git -C "$REPO" config commit.gpgsign false
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm base
  git -C "$REPO" update-ref refs/remotes/origin/main HEAD
  git -C "$REPO" checkout -qb change
}

commit() {
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm change
}

# --- Reading the records ------------------------------------------------------------------------

@test "the python3 these tests use has no yaml library to import" {
  run bare_python -c 'import yaml'
  [ "$status" -ne 0 ]
  [[ "$output" == *"No module named 'yaml'"* ]] || false
}

@test "index lists the owner's example records, accepted first, and the superseded one on --all" {
  examples
  run decisions index
  [ "$status" -eq 0 ]
  expect 'auth/2026-12-10-passwordless-login | adr | accepted | Login is passwordless (OTP only) | supersedes auth/2026-11-02-password-login
auth/otp-login | feature-log | accepted | OTP login
global/2026-12-28-decision-records | adr | accepted | Decisions are recorded in docs/decisions, independent of tooling'
  run decisions index auth --all
  [ "$status" -eq 0 ]
  expect 'auth/2026-12-10-passwordless-login | adr | accepted | Login is passwordless (OTP only) | supersedes auth/2026-11-02-password-login
auth/otp-login | feature-log | accepted | OTP login
auth/2026-11-02-password-login | adr | superseded | Login uses email and password'
}

@test "affects and validate read the owner's example records" {
  examples
  run decisions affects src/auth/login.py
  [ "$status" -eq 0 ]
  expect 'auth/2026-12-10-passwordless-login | adr | accepted | Login is passwordless (OTP only) | supersedes auth/2026-11-02-password-login
auth/otp-login | feature-log | accepted | OTP login'
  run decisions validate
  [ "$status" -eq 0 ]
  expect '4 records, 0 errors, 0 warnings'
}

@test "the shipped templates, filled in, are records every command reads" {
  local name
  mkdir -p "$RECORDS/auth"
  for name in adr feature-log; do
    sed -e 's/<one line, the decision itself>/Sign in with a code/' -e 's/<feature name>/Sign-in codes/' \
      -e 's/YYYY-MM-DD/2026-12-29/' -e 's/<name>/example-dev/' -e 's,src/<module>/<feature>/,src/auth/,' \
      -e 's,src/<module>/,src/auth/,' -e 's/<path or link>/docs\/spec.md/' -e 's/<number>/12/' \
      "$KIT/_templates/$name.md" >"$RECORDS/auth/$name.md"
  done
  run decisions index
  expect 'auth/feature-log | feature-log | accepted | Sign-in codes
auth/adr | adr | proposed | Sign in with a code'
  run decisions affects src/auth/login.py
  [[ "$output" == *'auth/feature-log | feature-log | accepted | Sign-in codes'* ]] || false
  run decisions validate
  [ "$status" -eq 0 ]
  expect '2 records, 0 errors, 0 warnings'
}

@test "a record may use quotes, comments, inline lists, two keys in one item and Windows line ends" {
  raw auth/forms 'type: "adr"   # one of two\ntitle: '"'"'It'"'"''"'"'s here: #1'"'"'\nstatus: accepted\n\n# when\ndate: 2026-12-29\naffects:\n- "src/auth/"\n- src/billing/ # money\nsupersedes:\nrelates_to: [auth/other, "auth/third"]\nevidence:\n  - spec: https://example.com/a#b\n    pr: 87\n  - https://example.com/c'
  record auth/other accepted src/auth/
  record auth/third accepted src/auth/
  sed -e 's/$/\r/' "$RECORDS/auth/other.md" >"$RECORDS/auth/other.crlf" && mv "$RECORDS/auth/other.crlf" "$RECORDS/auth/other.md"
  run decisions validate
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  expect '3 records, 0 errors, 0 warnings'
  run decisions affects src/billing/invoice.py
  expect "auth/forms | adr | accepted | It's here: #1"
}

@test "a single path after affects is that path" {
  raw auth/one 'type: adr\ntitle: One\nstatus: accepted\ndate: 2026-12-29\naffects: src/auth/'
  run decisions affects src/auth/login.py
  expect 'auth/one | adr | accepted | One'
  run decisions validate
  expect '1 records, 0 errors, 0 warnings'
}

# --- What it cannot read ------------------------------------------------------------------------

@test "validate names the file and the line of frontmatter it cannot read, with no traceback" {
  local good='type: adr\ntitle: T\nstatus: accepted\ndate: 2026-12-29\n' line text bad=""
  while IFS='|' read -r line text; do
    raw auth/broken "$text"
    run decisions validate
    case "$status $output" in
      *Traceback*) ;;
      "1 error: auth/broken.md:$line: "*) continue ;;
    esac
    bad="$bad
line $line of $text
$output"
  done <<CASES
3|type: adr\ntitle: Use X: it is faster\nstatus: accepted
3|type: adr\ntitle: \`affects\` lists more\nstatus: accepted
3|type: adr\ntitle: "never closed\nstatus: accepted
3|type: adr\ntitle: >\n  folded\nstatus: accepted
3|type: adr\nno field here\nstatus: accepted
4|type: adr\ntitle: T\ntitle: again
3|type: adr\n  title: T
3|type: adr\n\ttitle: T
7|${good}affects:\n\t- src/auth/
7|${good}affects:\n  - src: auth
8|${good}affects:\n  - src/auth/\n    - src/billing/
7|${good}affects:\n  -
6|${good}affects: {src: auth}
6|${good}affects: [src/auth/
7|${good}affects:\n  src/auth/
7|${good}supersedes:\n  - auth/one\naffects: [src/auth/]
7|${good}evidence:\n  - {pr: 87}
7|${good}evidence:\n  - - pr: 87
7|${good}affects: ~\n  - src/auth/
CASES
  [ -z "$bad" ] || { echo "$bad"; return 1; }
}

@test "a record with no frontmatter, or frontmatter that never ends, is named with its line" {
  mkdir -p "$RECORDS/auth"
  printf '# No frontmatter\n' >"$RECORDS/auth/none.md"
  printf -- '---\ntype: adr\ntitle: T\n' >"$RECORDS/auth/open.md"
  : >"$RECORDS/auth/zero.md"
  run decisions validate
  [ "$status" -eq 1 ]
  [[ "$output" == *'error: auth/none.md:1: missing frontmatter'* ]] || { echo "$output"; return 1; }
  [[ "$output" == *'error: auth/open.md:1: '* ]] || { echo "$output"; return 1; }
  [[ "$output" == *'error: auth/zero.md:1: missing frontmatter'* ]] || { echo "$output"; return 1; }
}

@test "a record that is not UTF-8 is named with its line" {
  mkdir -p "$RECORDS/auth"
  printf -- '---\ntype: adr\ntitle: caf\351\n---\n' >"$RECORDS/auth/latin.md"
  run decisions validate
  [ "$status" -eq 1 ]
  [[ "$output" == 'error: auth/latin.md:3: '* ]] || { echo "$output"; return 1; }
  [[ "$output" != *Traceback* ]] || { echo "$output"; return 1; }
}

@test "validate still says which field is missing or holds a value it does not know" {
  raw auth/thin 'type: note\nstatus: done\ndate: 2026-12-29\naffects: []\nrelates_to: [auth/gone]'
  run decisions validate
  [ "$status" -eq 1 ]
  expect "error: auth/thin: missing 'title'
error: auth/thin: missing 'affects'
error: auth/thin: type must be one of ['adr', 'feature-log']
error: auth/thin: status must be one of ['accepted', 'proposed', 'superseded']
error: auth/thin: references unknown record 'auth/gone'
1 records, 5 errors, 0 warnings"
}

# --- affects ------------------------------------------------------------------------------------

@test "affects lists the records of a file's parent folders, a proposed one with its status" {
  record auth/folder accepted src/auth/
  record auth/idea proposed src/
  record auth/old superseded src/auth/
  record billing/other accepted src/billing/
  run decisions affects src/auth/login.py
  [ "$status" -eq 0 ]
  expect 'auth/folder | adr | accepted | auth/folder
auth/idea | adr | proposed | auth/idea'
}

@test "affects says so when no record governs the file" {
  record billing/other proposed src/billing/
  run decisions affects src/auth/login.py
  [ "$status" -eq 0 ]
  expect '(no records)'
}

# --- supersedes ---------------------------------------------------------------------------------

@test "a proposed record leaves the accepted one it would replace as it is" {
  record auth/old accepted src/auth/
  record auth/new proposed src/auth/ 'supersedes: auth/old'
  run decisions validate
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  expect '2 records, 0 errors, 0 warnings'
  grep -qx 'status: accepted' "$RECORDS/auth/old.md"
}

@test "once the new record is accepted, validate asks for the old one to be superseded" {
  record auth/old accepted src/auth/
  record auth/new accepted src/auth/ 'supersedes: auth/old'
  run decisions validate
  [ "$status" -eq 1 ]
  expect "error: auth/old: superseded by auth/new but status is 'accepted'
2 records, 1 errors, 0 warnings"
  # A replacement that has been replaced in its turn still replaced the first one.
  record auth/new superseded src/auth/ 'supersedes: auth/old'
  record auth/newer accepted src/auth/ 'supersedes: auth/new'
  run decisions validate
  [ "$status" -eq 1 ]
  expect "error: auth/old: superseded by auth/new but status is 'accepted'
3 records, 1 errors, 0 warnings"
}

@test "a proposal beside the accepted replacement does not hide that the old record was replaced" {
  record auth/old accepted src/auth/
  record auth/a-new accepted src/auth/ 'supersedes: auth/old'
  record auth/b-idea proposed src/auth/ 'supersedes: auth/old'
  run decisions validate
  [ "$status" -eq 1 ]
  [[ "$output" == "error: auth/old: superseded by auth/a-new but status is 'accepted'"* ]] || { echo "$output"; return 1; }
}

# --- check-pr -----------------------------------------------------------------------------------

@test "check-pr refuses a watched change with no record, and one whose only record is unrelated" {
  record auth/login accepted src/auth/
  base
  echo change >"$REPO/src/auth/login.py"
  commit
  run decisions check-pr --base origin/main
  [ "$status" -eq 1 ]
  [[ "$output" == *'  src/auth/login.py'* ]] || { echo "$output"; return 1; }
  record billing/invoice accepted src/billing/
  commit
  run decisions check-pr --base origin/main
  [ "$status" -eq 1 ]
  # The author learns that the record was seen, and why it does not count.
  [[ "$output" == *'docs/decisions/billing/invoice.md'* ]] || { echo "$output"; return 1; }
}

@test "check-pr takes a changed record that governs a changed file" {
  record auth/login accepted src/auth/
  base
  echo change >"$REPO/src/auth/login.py"
  record auth/2026-12-29-codes proposed src/auth/login.py
  commit
  run decisions check-pr --base origin/main
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  expect 'Decision record updated: docs/decisions/auth/2026-12-29-codes.md'
}

@test "check-pr takes the ticked box, and not the unticked one" {
  base
  echo change >"$REPO/src/auth/login.py"
  commit
  PR_BODY='- [x] No decision change (bug fix)' run decisions check-pr --base origin/main
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  expect 'PR declares no decision change.'
  PR_BODY='- [ ] No decision change (bug fix)' run decisions check-pr --base origin/main
  [ "$status" -eq 1 ]
}

@test "check-pr asks nothing when no watched path changed" {
  base
  echo change >"$REPO/notes.txt"
  commit
  run decisions check-pr --base origin/main
  [ "$status" -eq 0 ]
  expect 'No watched paths changed; no decision record needed.'
}

@test "check-pr sees a watched file whose name is not plain ASCII" {
  base
  echo change >"$REPO/src/auth/café.py"
  commit
  run decisions check-pr --base origin/main
  [ "$status" -eq 1 ]
  [[ "$output" == *'src/auth/café.py'* ]] || { echo "$output"; return 1; }
}

@test "check-pr names the line of a config.yml it cannot read, and the ref git does not know" {
  base
  echo change >"$REPO/src/auth/login.py"
  commit
  run decisions check-pr --base origin/gone
  [ "$status" -eq 1 ]
  [[ "$output" == *'origin/gone'* && "$output" != *Traceback* ]] || { echo "$output"; return 1; }
  printf 'watched_paths:\n  - src: auth\n' >"$RECORDS/config.yml"
  run decisions check-pr --base origin/main
  [ "$status" -eq 1 ]
  [[ "$output" == 'error: docs/decisions/config.yml:2: '* && "$output" != *Traceback* ]] || { echo "$output"; return 1; }
}

# --- The pages around the script ----------------------------------------------------------------

@test "every command in the kit's README runs as written, on python3 alone" {
  local commands command
  examples
  commands="$(grep -E '^python' "$KIT/README.md" | sed 's/ *#.*//')"
  [ "$(printf '%s\n' "$commands" | wc -l)" -ge 4 ]
  while read -r command; do
    [[ "$command" == 'python3 scripts/decisions.py '* ]] || { echo "not python3: $command"; return 1; }
    # shellcheck disable=SC2086 # the command's words, as a shell reads them
    run decisions ${command#python3 scripts/decisions.py }
    [ "$status" -eq 0 ] || { echo "$command: $output"; return 1; }
  done <<<"$commands"
}

@test "the workflow's own steps check a pull request, with nothing to install" {
  local steps
  steps="$(sed -n 's/^ *run: //p' "$KIT/workflow.yml")"
  [[ "$steps" == *'decisions.py validate'* && "$steps" == *'decisions.py check-pr'* ]] || { echo "$steps"; return 1; }
  [[ "$steps" != *pip* ]] || { echo "$steps"; return 1; }
  record auth/login accepted src/auth/
  base
  echo change >"$REPO/src/auth/login.py"
  commit
  cd "$REPO"
  BASE=origin/main PR_BODY='- [x] No decision change' run bash -ec "$steps"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  BASE=origin/main PR_BODY='' run bash -ec "$steps"
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
}

@test "the box the pull request section offers is the one check-pr reads" {
  local section
  base
  echo change >"$REPO/src/auth/login.py"
  commit
  section="$(cat "$KIT/pull-request-section.md")"
  PR_BODY="$section" run decisions check-pr --base origin/main
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  PR_BODY="${section/- \[ \] No decision/- [x] No decision}" run decisions check-pr --base origin/main
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
}

@test "the AGENTS.md section is one section, on python3, with a look-up that needs no Python" {
  local section="$KIT/agents-section.md"
  [ "$(grep -c '^## ' "$section")" -eq 1 ]
  [ "$(head -1 "$section")" = '## Decision records' ]
  grep -qF 'python3 scripts/decisions.py affects' "$section"
  ! grep -E 'python ' "$section" "$KIT/README.md" || false
  grep -qF 'Without Python' "$section"
}

# --- Adding the kit to a project ----------------------------------------------------------------

GUIDE="$KIT/../../setup/decision-records.md"

@test "the guide that adds the kit names every file of it, and no other" {
  local file named
  [ -f "$GUIDE" ]
  for file in $(cd "$KIT" && find . -type f ! -name '*.pyc' | sed 's,^\./,,'); do
    grep -qF "| \`$file\` |" "$GUIDE" || { echo "the guide leaves out $file"; return 1; }
  done
  named="$(sed -n 's/^| `\([^`]*\)` |.*/\1/p' "$GUIDE")"
  for file in $named; do
    [ -f "$KIT/$file" ] || { echo "the guide names $file, which the kit does not hold"; return 1; }
  done
}

@test "the first record, filled in, governs the log and AGENTS.md" {
  mkdir -p "$RECORDS/global"
  sed -e 's/YYYY-MM-DD/2026-12-29/' -e 's/<name>/example-dev/' "$KIT/first-record.md" \
    >"$RECORDS/global/2026-12-29-decision-records.md"
  run decisions validate
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  expect '1 records, 0 errors, 0 warnings'
  run decisions affects AGENTS.md docs/decisions/config.yml
  [[ "$output" == 'global/2026-12-29-decision-records | adr | accepted | '* ]] || { echo "$output"; return 1; }
}

# --- The page in docs/ --------------------------------------------------------------------------

PAGE="$BATS_TEST_DIRNAME/../docs/decision-records.md"

# installed — the project as the guide leaves it: the kit's files in their places, one record.
installed() {
  mkdir -p "$RECORDS/global" "$REPO/.github/workflows"
  sed -e 's/YYYY-MM-DD/2026-12-29/' -e 's/<name>/example-dev/' "$KIT/first-record.md" \
    >"$RECORDS/global/2026-12-29-decision-records.md"
  cat "$KIT/agents-section.md" >>"$REPO/AGENTS.md"
  printf '%s\n' @AGENTS.md >"$REPO/CLAUDE.md"
  cp "$KIT/workflow.yml" "$REPO/.github/workflows/decisions.yml"
}

@test "every command on the documentation page runs in a project that has just got the log" {
  local commands command
  installed
  commands="$(awk '/^```bash/ { on = 1; next } /^```/ { on = 0 } on' "$PAGE")"
  [ "$(printf '%s\n' "$commands" | grep -c '^python3 scripts/decisions.py ')" -ge 4 ] || { echo "$commands"; return 1; }
  while read -r command; do
    [[ "$command" == 'python3 scripts/decisions.py '* ]] || { echo "not checked here: $command"; return 1; }
    # shellcheck disable=SC2086 # the command's words, as a shell reads them
    run decisions ${command#python3 scripts/decisions.py }
    [ "$status" -eq 0 ] || { echo "$command: $output"; return 1; }
    [ "$output" != '(no records)' ] || { echo "$command finds nothing"; return 1; }
  done <<<"$commands"
}

@test "every file the announcement names is in a project that has the log" {
  local text file files
  installed
  text="$(awk '/^```text/ { on = 1; next } /^```/ { on = 0 } on' "$PAGE")"
  files="$(printf '%s\n' "$text" | grep -oE '(docs|scripts)/[A-Za-z0-9_./-]+|[A-Z]+\.md' | sed 's/\.$//' | sort -u)"
  [ "$(printf '%s\n' "$files" | wc -l)" -ge 5 ] || { echo "$files"; return 1; }
  while read -r file; do
    [ -e "$REPO/$file" ] || [ -e "$RECORDS/$file" ] || { echo "names $file, which the log does not have"; return 1; }
  done <<<"$files"
  # What the owner's first text asked for and the log does not have.
  [[ "$text" != *hooksPath* && "$text" != *.githooks* ]] || { echo "asks for a hook"; return 1; }
}
