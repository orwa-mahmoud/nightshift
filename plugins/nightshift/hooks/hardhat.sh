#!/usr/bin/env bash
# hardhat.sh — the pre-tool guard for every host, run through hooks/run.sh <host> hardhat.
# Mechanical safety from explicit owner policy; the host's tool names and wire format come from
# hosts/<host>.sh.
#
# Every rule is shift-scoped and read from the owner's .nightshift/rules.json. toolDeny uses the
# host's exact tool names: a non-empty message denies, an empty message allows, and an unlisted
# optional tool is allowed. Each question tool the host has is a required entry, so its policy is
# never supplied by a hidden fallback:
#   protectedDirs        space/pipe-separated dir names never to git add/commit/tag/remote
#   expectedEmail        commits must be authored by this identity
#   neverCommitPatterns  staged diff (git diff --cached) must not match this grep -E pattern
#   forbiddenCommands    deny any command matching this grep -E pattern during a shift
#                        (the no-push recipe: set it to 'git .*push')
#   elevation            per-category policy and grep -E pattern for the five categories that
#                        create system state (sudo, containers, global-packages, daemons,
#                        external-services); denied by default, lifted by the owner in
#                        rules.json or for one shift in shift-policy.json. Hardhat is
#                        hardening, not a sandbox.
# An env var of the matching NIGHTSHIFT_ name overrides the file for the session; the file
# itself is guarded during a shift, so only the owner sets or lifts a rule.
#
# The two commit guards read git, so they resolve the repository the commit lands in (see
# repo_root in lib.sh) rather than assuming it is the project dir. When that repository cannot
# be identified they deny: a guard that cannot look is never a guard that approves.
set -u

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"
# shellcheck source=plugins/nightshift/hooks/shared/hardhat-core.sh
. "${BASH_SOURCE[0]%/*}/shared/hardhat-core.sh"

ns_hook_read_input "$@"
TOOL="$NS_IN_TOOL"
CMD="$NS_IN_CMD"
# shellcheck disable=SC2034 # read by hardhat-core.sh
CWD="$NS_IN_CWD"
SID="$NS_IN_SESSION_ID"
TPATH="$NS_IN_TRANSCRIPT"
INPUT="$NS_IN_RAW"

HOST_DIR="$(ns_hook_project_dir)"
ns_hook_idle_exit "$HOST_DIR"
LINK_ERROR=""
PROJECT_DIR="$(ns_workspace_root "$HOST_DIR" 2>/dev/null)" || LINK_ERROR=1
NS="$PROJECT_DIR/.nightshift"
# The run this session works on, before any file of one run is resolved.
ns_select_session_run "$NS" "$SID"
ns_rules_hold "$NS"
declare PUNCH ENDED ARMED
ns_layout_set PUNCH "$NS" punch-list
ns_layout_set ENDED "$NS" ended
ns_layout_set ARMED "$NS" armed

deny() {
  ns_hook_emit_deny "$(ns_expand_injected_paths "$PROJECT_DIR" "$1")"
  exit 0
}

[ -z "$LINK_ERROR" ] || deny "BLOCKED: .nightshift-link is invalid. Open the correct project task or repair the explicit link to an absolute workspace containing .nightshift/."
STATE_KIND="$(ns_state_kind "$PROJECT_DIR")"
case "$STATE_KIND" in
  malformed | future)
    deny "BLOCKED: $(ns_state_refuse_message "$STATE_KIND")"
    ;;
esac

# A commit message must not read as the command it mentions, so blank the message argument
# before matching. Only that argument: scrubbing every quoted span would also hide a genuinely
# forbidden command that happens to be quoted, such as sh -c "git push".
SCRUBBED="$(ns_hardhat_scrub "$CMD")"
LEASE_COMMAND="$CMD"
ns_list_has "$TOOL" "$NS_HOST_SHELL_TOOLS" && LEASE_COMMAND="$SCRUBBED"
LEASE_NONCE="${NIGHTSHIFT_LEASE_NONCE:-}"
LEASE_GENERATION="${NIGHTSHIFT_LEASE_GENERATION:-}"

# A host plugin loaded inside another host's conversation stands down; that host's own copy owns
# the surface.
STANDS_DOWN=0
if ns_host_has host_stands_down && host_stands_down "$NS" "$TPATH"; then
  STANDS_DOWN=1
fi

# Which copy of the plugin answered this session. A second copy running the same hooks is what
# Start refuses and Doctor names; a copy that stands down is not one.
[ "$STANDS_DOWN" -eq 1 ] || ns_hook_copy_note "$NS" "$NS_HOST" "$SID" "$NS_PLUGIN_DIR"

# The plan room holds whether or not a shift is armed: planning comes before the shift.
plan_reason="$(ns_hardhat_plan_room_reason "$TOOL" "$INPUT" "$SCRUBBED" "$CMD" "$SID" "$NS_HOST")"
case "$?" in
  0) deny "$plan_reason" ;;
  3) exit 0 ;;
esac

# Every remaining rule is shift-scoped: inert unless a shift is truly active. A stop-work order
# is a request, not the ending — the agent keeps working until its next stop attempt, which is
# exactly when the site rules still matter. The gate writes ENDED when it actually releases, and
# that is what stands these rules down.
if ! ns_hardhat_active; then
  if [ "${NIGHTSHIFT_REVIVAL:-}" = "1" ]; then
    if [ ! -f "$ARMED" ] || [ ! -f "$PUNCH" ] || { [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; } \
      || ! ns_lease_nonce_matches "$NS" "$NS_HOST" "$LEASE_NONCE" "$LEASE_GENERATION"; then
      deny "BLOCKED: this recovered worker no longer owns an active shift. Do not continue after clock-out."
    fi
  fi
  exit 0
fi

# A payload that is not a JSON object hides what the call would do from every guard below.
if ns_hardhat_payload_unreadable "$INPUT"; then
  deny "$(ns_hardhat_refuse_unreadable "$NS")"
fi

# Process ownership is runtime state for the whole site, not agent-editable state. This narrow
# protection applies even to helper conversations; all of their ordinary project work stays free.
if ns_hardhat_payload_targets_lease "$TOOL" "$INPUT" "$LEASE_COMMAND"; then
  deny "BLOCKED: the process lease is runtime-owned, as is its mutex identity. Do not read, delete, or rewrite either file; issue STOP from another session if ownership must be reset."
fi

# Owner emergency helpers may run from the bound or fenced conversation. Exact plugin
# binaries only; this is not a bypass of lease or control files.
if ns_hardhat_is_command_tool "$TOOL"; then
  NS_PLUGIN_ROOT="$NS_PLUGIN_DIR"
  if ns_hardhat_trusted_shift_control "$CMD" "$NS_PLUGIN_ROOT" "$PROJECT_DIR"; then
    exit 0
  fi
fi

[ "$STANDS_DOWN" -eq 0 ] || exit 0

# The conversation record preserves continuity; the lease names the process generation allowed
# to act on it. A host whose interactive process ancestry this hook can vouch for records that
# process's pid and start time; elsewhere those lines stay empty. Every watchman spawn instead
# carries a unique nonce and generation, so an old process with the same session id is fenced
# before its next observable tool call.
CURRENT_PID=""
CURRENT_START=""
if [ "$NS_HOST_VOUCHES_ANCESTRY" = 1 ]; then
  ns_host_process "$NS_HOST" "$NS" "$$"
  CURRENT_PID="$NS_CURRENT_PID"
  CURRENT_START="$NS_CURRENT_START"
fi
PROBE=0
ns_hardhat_binding_probe "$TOOL" "$CMD" && PROBE=1
ns_shift_unbound "$NS_HOST" hardhat "$PROBE"
own_rc=$?
[ "$own_rc" -eq 1 ] && exit 0
[ "$own_rc" -eq 2 ] && deny "$NS_SHIFT_FAIL"
# Only the binding-tool set writes the record, and only for a caller ns_shift_unbound let through;
# the catch-all matcher must not let a passive helper Read, search, or MCP call steal the shift.
if ! ns_session_present "$NS" && [ -n "$SID" ] && ns_list_has "$TOOL" "$NS_HOST_BINDING_TOOLS"; then
  SESSION_HOST="$NS_HOST"
  ! ns_host_has host_session_host || SESSION_HOST="$(host_session_host "$TPATH")"
  ns_session_claim "$NS" "$SID" "$TPATH" "$CURRENT_PID" "$CURRENT_START" "$SESSION_HOST" || true
fi
ns_shift_rebind "$NS_HOST" "$CURRENT_PID" "$CURRENT_START" hardhat
own_rc=$?
[ "$own_rc" -eq 1 ] && exit 0
[ "$own_rc" -eq 2 ] && deny "$NS_SHIFT_FAIL"
REC="$NS_SHIFT_REC"

# Start's distinctive probe is also its compare-and-set result. A losing concurrent Start is
# denied here instead of silently becoming an unrestricted helper after another session won.
if ns_hardhat_binding_probe "$TOOL" "$CMD"; then
  if [ -z "$SID" ] || [ -z "$REC" ]; then
    deny "BLOCKED: Start could not bind this session atomically. Issue STOP, inspect with Doctor, and retry Start."
  fi
  if [ "$SID" != "$REC" ]; then
    deny "BLOCKED: another session already owns this shift. Reopen that conversation or issue STOP before running Start again."
  fi
fi

# A conversation the shift has moved away from is refused with a pointer to where it went.
if ns_host_has host_stale_origin && host_stale_origin "$NS" "$SID"; then
  deny "$(host_stale_origin_message "$NS" "$PROJECT_DIR")"
fi
ns_shift_authorize "$NS_HOST" "$CURRENT_PID" "$CURRENT_START" hardhat
own_rc=$?
[ "$own_rc" -eq 1 ] && exit 0
[ "$own_rc" -eq 2 ] && deny "$NS_SHIFT_FAIL"

# Tool rules use the canonical tool_name from this host. The catch-all manifest sends every
# observable pre-tool call here; tools the host does not expose to hooks remain outside it.
# shellcheck disable=SC2034 # read by hardhat-core.sh
TOOL_RULES="$(ns_tool_rules "$PROJECT_DIR" "${NIGHTSHIFT_TOOL_RULES:-}")"
if ns_hardhat_tool_deny_broken; then
  deny "$(ns_hardhat_tool_rules_message "$PROJECT_DIR")"
fi

# The active agent never inspects or changes the owner's rules through any observable tool.
# Inspect target-bearing arguments and patch headers, not unrelated prose in a payload: the
# scrubbed command keeps every redirection target and drops the body of a quoted here-document,
# which is the file being written rather than a command naming it.
if ns_hardhat_payload_targets_rules "$TOOL" "$INPUT" "$SCRUBBED"; then
  deny "BLOCKED: the rules file is the owner's — the night neither reads nor rewrites its own rules. Park the need in $(ns_hardhat_state_name parking-lot) and keep working."
fi
if ns_hardhat_payload_targets_control "$TOOL" "$INPUT" "$SCRUBBED"; then
  deny "BLOCKED: shift control files are owner-owned while the night is armed. Do not delete or forge .shift-armed, .ended, STOP, .shift-session, work-target, work-mode, shift-policy.json, shift-defaults.json, or deadline, and do not delete the punch list. Park the need in $(ns_hardhat_state_name parking-lot) and keep working."
fi

# A spent hard budget leaves only wrap-up until its item is closed.
if budget_label="$(ns_budget_hard_open "$NS")" && ! ns_hardhat_restricted_allows "$TOOL" "$INPUT" "$SCRUBBED" wrapup; then
  deny "BLOCKED: $budget_label reached its hard budget. $(ns_budget_wrapup "$budget_label")"
fi

# A permitted question is not a command; the command guards have no business with it.
for question in $NS_HOST_QUESTION_TOOLS; do
  if [ "$TOOL" = "$question" ] || { [ -z "$TOOL" ] && ns_hook_mentions_tool "$question"; }; then
    if m="$(ns_hardhat_required_tool_deny_reason "$question")"; then deny "$m"; fi
    exit 0
  fi
done
if m="$(ns_hardhat_tool_deny_reason "$TOOL")"; then deny "$m"; fi

if ns_hardhat_is_command_tool "$TOOL"; then
  # Command guards are the only readers of these four keys. Read them here so every
  # other pre-tool call skips four rules-file parses.
  # shellcheck disable=SC2034 # read by hardhat-core.sh
  PROTECTED_DIRS="$(rule "$PROJECT_DIR" protectedDirs "${NIGHTSHIFT_PROTECTED_DIRS:-}")"
  # shellcheck disable=SC2034 # read by hardhat-core.sh
  EXPECTED_EMAIL="$(rule "$PROJECT_DIR" expectedEmail "${NIGHTSHIFT_EXPECTED_EMAIL:-}")"
  # shellcheck disable=SC2034 # read by hardhat-core.sh
  NEVER_COMMIT_PATTERNS="$(rule "$PROJECT_DIR" neverCommitPatterns "${NIGHTSHIFT_NEVER_COMMIT_PATTERNS:-}")"
  # shellcheck disable=SC2034 # read by hardhat-core.sh
  FORBIDDEN_COMMANDS="$(rule "$PROJECT_DIR" forbiddenCommands "${NIGHTSHIFT_FORBIDDEN_COMMANDS:-}")"
  if reason="$(ns_hardhat_command_reason)"; then
    deny "$reason"
  fi
fi

exit 0
