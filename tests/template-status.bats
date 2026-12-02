#!/usr/bin/env bats
# An owner template copied from a plugin file carries a marker; template-status tells the owner when
# the plugin's file has changed since, and never touches the owner's copy. Each case runs on the
# POSIX runtime and, where pwsh is installed, on the native Windows one.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
NS="$PLUGIN/runtime/ns"
WIN="$PLUGIN/runtime/windows/template-status.ps1"
PWSH_BIN="$(command -v pwsh 2>/dev/null || true)"
KEEP=skills/nightshift/references/history/keep-drop.md
STACK=skills/nightshift/references/templates/gates-stack.md

status_of() { # <runtime> <workspace>
  if [ "$1" = bash ]; then
    "$NS" template-status --project "$2"
  else
    "$PWSH_BIN" -NoProfile -NonInteractive -File "$WIN" -Project "$2"
  fi
}

# site — a workspace whose settings name one template in each state.
site() {
  W="$BATS_TEST_TMPDIR/site"
  mkdir -p "$W/.nightshift" "$W/notes"
  { "$NS" template-status stamp "$KEEP"; cat "$PLUGIN/$KEEP"; } >"$W/notes/keep.md"
  { "$NS" template-status stamp "$STACK" | sed 's/ [0-9a-f]\{64\} -->/ 0000000000000000000000000000000000000000000000000000000000000000 -->/'
    printf 'my stack\n'; } >"$W/notes/stack.md"
  printf '<!-- nightshift-template: skills/retired.md 0.40.0 abc -->\nold\n' >"$W/notes/old.md"
  printf 'written from scratch\n' >"$W/notes/mine.md"
  jq '.archive.historyTemplatePath = "notes/keep.md" | .catalogs.gates.template = "notes/stack.md"
      | .archive.templatePath = "notes/old.md" | .receipts.templatePath = "notes/mine.md"
      | .handoff.templatePath = "notes/none.md"' \
    "$PLUGIN/config/nightshift-rules-template.json" >"$W/.nightshift/rules.json"
}

@test "a stamp names the plugin file, the plugin's version and a digest of that file" {
  run "$NS" template-status stamp "$KEEP"
  [ "$status" -eq 0 ]
  version="$(jq -r .version "$PLUGIN/.claude-plugin/plugin.json")"
  sum="$(tr -d '\r' <"$PLUGIN/$KEEP" | shasum -a 256 | cut -d' ' -f1)"
  [ "$output" = "<!-- nightshift-template: $KEEP $version $sum -->" ]
  if [ -n "$PWSH_BIN" ]; then
    run "$PWSH_BIN" -NoProfile -NonInteractive -File "$WIN" stamp "$KEEP"
    [ "$output" = "<!-- nightshift-template: $KEEP $version $sum -->" ]
  fi
  run "$NS" template-status stamp skills/no-such-file.md
  [ "$status" -eq 1 ]
}

@test "each owner template reads as current, behind, gone, unmarked or missing, alike on both runtimes" {
  site
  before="$(cat "$W"/notes/*.md | shasum)"
  version="$(jq -r .version "$PLUGIN/.claude-plugin/plugin.json")"
  for rt in bash ${PWSH_BIN:+pwsh}; do
    run status_of "$rt" "$W"
    [ "$status" -eq 0 ]
    [ "$output" = "current   notes/keep.md (from $KEEP $version)
gone      notes/old.md (from skills/retired.md 0.40.0; the plugin no longer ships it)
behind    notes/stack.md (from $STACK $version; the plugin's file has changed since; plugin $version)
missing   notes/none.md (named by handoff.templatePath but not there)
unmarked  notes/mine.md (no marker: not copied from a plugin file, or copied before markers)" ] \
      || { echo "$rt: $output"; return 1; }
  done
  [ "$(cat "$W"/notes/*.md | shasum)" = "$before" ]
}

@test "a copy saved with Windows line endings still reads as current" {
  site
  sed 's/$/\r/' "$W/notes/keep.md" >"$W/notes/crlf.md"
  jq '.archive.historyTemplatePath = "notes/crlf.md"' "$W/.nightshift/rules.json" >"$W/r.json"
  mv "$W/r.json" "$W/.nightshift/rules.json"
  run status_of bash "$W"
  printf '%s\n' "$output" | grep -q '^current   notes/crlf.md '
}

@test "a new catalog entry starts without its template's marker" {
  W="$BATS_TEST_TMPDIR/catalog"
  mkdir -p "$W/.nightshift" "$W/tpl"
  printf '3\n' >"$W/.nightshift/state-version"
  { "$NS" template-status stamp "$STACK"; cat "$PLUGIN/$STACK"; } >"$W/tpl/stack.md"
  jq '.catalogs.gates.template = "tpl/stack.md"' "$PLUGIN/config/nightshift-rules-template.json" \
    >"$W/.nightshift/rules.json"
  (cd "$W" && "$NS" catalog-new --catalog gates --key mystack >/dev/null)
  cmp "$W/.nightshift/catalogs/gates/mystack.md" "$PLUGIN/$STACK"
  if [ -n "$PWSH_BIN" ]; then
    "$PWSH_BIN" -NoProfile -NonInteractive -File "$PLUGIN/runtime/windows/catalog-new.ps1" \
      -Project "$W" -Catalog gates -Key winstack >/dev/null
    cmp "$W/.nightshift/catalogs/gates/winstack.md" "$PLUGIN/$STACK"
  fi
}
