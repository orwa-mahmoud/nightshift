#!/usr/bin/env bash
# start-preflight.sh — the Start skill's one preflight. Prints one verdict per line.
#
#   start-preflight.sh --project DIR [--host claude|codex|cursor]
#                      [--phase preflight|snapshot|worktree|bind] [--dry-run]
#
# Verdict grammar, one per line. The verdict sentence is byte-identical on POSIX and native
# Windows; only interpolated paths and a parser's own diagnostic tail differ.
#
#   ok <topic> <detail>      a resolved fact the skill may report
#   warn <topic> <detail>    arm anyway, but say this to the owner
#   refuse <topic> <detail>  do not arm
#   repair <text>            the exact repair for the refusal above it
#
# Phase preflight covers everything before `.shift-armed`; phase snapshot records the plain Start's
# shift policy right before arming; phase worktree gives a shift.isolation worktree shift its own
# worktree and branch, after the snapshot and before arming; phase bind checks that one plugin copy
# answers the session and classifies the Codex identity, after the binding probe and before the
# watchman.
#
# Exit: 0 may arm · 1 refused · 2 usage
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
_here="$(cd -P "$_here" && pwd)" || exit 2
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"
# shellcheck source=plugins/nightshift/lib/control.sh
. "$_here/../lib/control.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-$PWD}}"
HOST_NAME=""
PHASE=preflight
DRY_RUN=0
ENDED_GROUP=""

while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'start-preflight: --project needs a value\n' >&2; exit 2; }
      PROJECT="$2"; shift 2 ;;
    --host)
      [ $# -ge 2 ] || { printf 'start-preflight: --host needs a value\n' >&2; exit 2; }
      HOST_NAME="$2"; shift 2 ;;
    --phase)
      [ $# -ge 2 ] || { printf 'start-preflight: --phase needs a value\n' >&2; exit 2; }
      PHASE="$2"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 2 ;;
    *) printf 'start-preflight: unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done

case "$PHASE" in
  preflight | snapshot | worktree | bind) ;;
  *) printf 'start-preflight: unknown phase: %s\n' "$PHASE" >&2; exit 2 ;;
esac

if [ -z "$HOST_NAME" ]; then
  HOST_NAME="$(ns_env_host "$_here/..")"
elif ! ns_host_known "$HOST_NAME"; then
  printf 'start-preflight: unknown host: %s\n' "$HOST_NAME" >&2
  exit 2
fi

REFUSED=0
# shellcheck disable=SC2034 # read by state.sh
NS_EXPLAIN_FILE="$_here/../lib/preflight-explain.txt"
ok()     { printf 'ok %s\n' "$1"; }
repair() { printf 'repair %s\n' "$1"; }
# A warn or a refuse carries its own explanation, so no verdict site has to remember to print one.
# `ok` lines get none: a resolved fact explains itself.
warn()   { printf 'warn %s\n' "$1"; ns_explain_emit "$(ns_explain_topic "$1")"; }
refuse() { REFUSED=1; printf 'refuse %s\n' "$1"; ns_explain_emit "$(ns_explain_topic "$1")"; }

HOST_ROOT="$(cd -P "$PROJECT" 2>/dev/null && pwd)" || {
  refuse "workspace cannot resolve the project path $PROJECT"
  repair "invoke Start from the host-opened project folder"
  exit 1
}

WORKSPACE="$HOST_ROOT"
if [ -e "$HOST_ROOT/.nightshift-link" ] || [ -L "$HOST_ROOT/.nightshift-link" ]; then
  if WORKSPACE="$(ns_workspace_root "$HOST_ROOT" 2>/dev/null)"; then
    ok "link $HOST_ROOT -> $WORKSPACE"
  else
    refuse "link .nightshift-link does not name one existing Nightshift workspace"
    repair "rewrite .nightshift-link with one absolute path to a directory that already holds .nightshift/, or run link-workspace with an owner-provided path"
    exit 1
  fi
fi

NS="$WORKSPACE/.nightshift"
# Bound for the caller's run. With several runs and none named, per-run keys land on .unnamed until
# the single open run below is chosen and these paths are bound again.
bind_layout_paths() {
  ns_layout_set PUNCH "$NS" punch-list
  ns_layout_set LOG "$NS" shift-log
  ns_layout_set DEADLINE "$NS" deadline
  ns_layout_set WATCHMAN_PID "$NS" watchman
  ns_layout_set STOP "$NS" stop
  ns_layout_set POLICY "$NS" shift-policy
  ns_layout_set RULES "$NS" rules
  ns_layout_set PROVISION_TXN "$NS" provision-transaction
  ns_layout_set PENDING_FILING "$NS" pending-filing
  ns_layout_set LEASE "$NS" lease
  ns_layout_set ENDED "$NS" ended
  ns_layout_set WORK_ORDERS "$NS" work-orders
  ns_layout_set WORK_MODE_FILE "$NS" work-mode
  ns_layout_set WORK_TARGET_FILE "$NS" work-target
  ns_layout_set DRAFTING_TABLE "$NS" drafting-table
  ns_layout_set ARMED "$NS" armed
}
declare PUNCH LOG DEADLINE WATCHMAN_PID STOP POLICY RULES PROVISION_TXN PENDING_FILING LEASE ENDED WORK_ORDERS WORK_MODE_FILE WORK_TARGET_FILE DRAFTING_TABLE ARMED
bind_layout_paths
ok "host $HOST_NAME"
ok "workspace $WORKSPACE"

# The hooks answer for whatever directory the host opened, and the markers this start is about to
# write land under the workspace resolved above. When a host was launched in a parent folder and
# the working directory moved afterwards, those are two different places: the shift would arm in
# one and its session and lease would be recorded against the other. Nightshift does not guess
# which was meant — it names both and refuses before anything is armed.
HOST_PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-}}"
if [ -n "$HOST_PROJECT" ]; then
  HOST_PROJECT_ABS="$(cd -P "$HOST_PROJECT" 2>/dev/null && pwd)" || HOST_PROJECT_ABS=""
  if [ -n "$HOST_PROJECT_ABS" ] && [ "$HOST_PROJECT_ABS" != "$HOST_ROOT" ]; then
    BOUND="$HOST_PROJECT_ABS"
    if [ -e "$HOST_PROJECT_ABS/.nightshift-link" ] || [ -L "$HOST_PROJECT_ABS/.nightshift-link" ]; then
      BOUND="$(ns_workspace_root "$HOST_PROJECT_ABS" 2>/dev/null)" || BOUND="$HOST_PROJECT_ABS"
    fi
    if [ "$BOUND" != "$WORKSPACE" ]; then
      refuse "binding the host opened $HOST_PROJECT_ABS and this start was given $HOST_ROOT, which resolve to different workspaces ($BOUND and $WORKSPACE)"
      # Relaunching is not the only way out. When the owner named the workspace they meant, the
      # link is made from here and this conversation carries on; the link binds the host root
      # rather than this one conversation, which is why it takes their say-so.
      repair "reopen the host on the project you mean, then run Start again"
      repair "or, if $WORKSPACE is the workspace you meant, link it from this session with ns link-workspace --host-root \"$HOST_PROJECT_ABS\" --workspace \"$WORKSPACE\", then run the preflight and the binding probe again - this conversation carries on. The link binds the host root, not this one conversation, which is why it takes the owner's say-so"
      exit 1
    fi
  fi
fi

if [ ! -d "$NS" ] || [ -L "$NS" ]; then
  refuse "workspace no usable .nightshift/ at $WORKSPACE"
  repair "run Nightshift setup in this project before starting a shift"
  exit 1
fi

# Hooks keep their bookkeeping in whatever folder the host opened, so a .nightshift/ alone is not a
# site. Setup leaves at least one of these behind; with none of them there is no shift here to run.
declare SITE_FILE
SITE_FOUND=0
for key in punch-list rules work-orders drafting-table work-mode work-target; do
  ns_layout_set SITE_FILE "$NS" "$key"
  if [ -e "$SITE_FILE" ] || [ -L "$SITE_FILE" ]; then
    SITE_FOUND=1
    break
  fi
done
if [ "$SITE_FOUND" -eq 0 ]; then
  refuse "workspace $WORKSPACE has no Nightshift site - .nightshift/ holds no punch list, rules, staged work or work target"
  repair "if the shift lives in another folder, link it from here with ns link-workspace --host-root \"$HOST_ROOT\" --workspace <that folder>, then run Start again"
  repair "otherwise run Nightshift setup in this project before starting a shift"
  exit 1
fi

# ---------------------------------------------------------------- phase bind
# Codex exposes task identity through hook payloads, so the recorded id can only be classified
# after the binding probe has written .shift-session.
if [ "$PHASE" = bind ]; then
  # A refused bind takes back what this start armed: its marker, the session the probe claimed and
  # the lease, in this one process, so no hook call in between can claim the lease again.
  undo_start() { # <topic>
    local session_file
    [ "$DRY_RUN" -eq 0 ] || return 0
    ns_layout_set session_file "$NS" session
    rm -f "$ARMED" "$session_file"
    if ns_lease_reset_stale "$NS"; then
      ns_shift_log "$NS" "start: refused at bind ($1) - removed .shift-armed and .shift-session and reset the lease; nothing was armed"
      ok "disarmed removed .shift-armed and .shift-session and reset the lease"
    else
      ns_shift_log "$NS" "start: refused at bind ($1) - removed .shift-armed and .shift-session; the lease could not be reset"
      refuse "lease could not be reset after the refused start at $LEASE"
      repair "run Nightshift reset to clear the lease, then run Start again"
    fi
  }
  SID="$(ns_session_line "$NS" 1)"
  REC_HOST="$(ns_session_host "$NS")"
  ok "session-host $REC_HOST"
  # The binding probe ran every copy's guard once, so a second copy of the plugin has recorded itself
  # by now. Two copies write every usage mark and receipt twice, in two versions' formats.
  COPIES="$(ns_hook_copies "$NS" "$REC_HOST" 600)"
  if [ "$(printf '%s' "$COPIES" | grep -c .)" -gt 1 ]; then
    refuse "copies $(printf '%s' "$COPIES" | grep -c .) Nightshift copies answer this $REC_HOST session: $(printf '%s\n' "$COPIES" | awk -F '\t' 'NF { printf "%s%s (%s)", sep, $1, $2; sep = " and " }') - each writes every usage mark and receipt again"
    repair "disable the extra copy in this host's plugin settings and leave copies installed by another host enabled, start a new conversation, and run Start again"
    undo_start copies
    exit 1
  fi
  # A host whose recorded identity decides how a revival resumes checks it here.
  ns_host_call "$REC_HOST" host_check_identity "$SID"
  [ "$?" -ne 3 ] || ok "session-identity not-applicable"
  if [ "$REFUSED" -ne 0 ]; then
    undo_start session-identity
    exit 1
  fi
  exit 0
fi

# ------------------------------------------------------------ phase snapshot
# Start runs this right before it arms, after any draft or order was cut into the list, so the gate
# holds the shift to the contract and items it actually starts with. A composed shift already has
# its snapshot and keeps it. With file maps on, the commit the shift starts on is recorded here too.
if [ "$PHASE" = snapshot ]; then
  if [ -e "$POLICY" ] || [ -L "$POLICY" ]; then
    ok "snapshot composed - this shift keeps the policy it was composed with"
    [ "$DRY_RUN" -eq 1 ] || { ns_filemap_start "$WORKSPACE" || :; ns_punch_list_note "$NS" "$PUNCH" || :; }
    exit 0
  fi
  OPEN="$(ns_open_boxes "$PUNCH" 2>/dev/null)" || OPEN=0
  case "$OPEN" in '' | *[!0-9]*) OPEN=0 ;; esac
  if [ "$OPEN" -eq 0 ]; then
    warn "snapshot none recorded - the punch list has no open item to hold a shift to"
    exit 0
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    ok "snapshot dry-run - nothing recorded"
    exit 0
  fi
  if SNAPSHOT_ID="$(ns_start_snapshot "$WORKSPACE" "$_here/shift-policy.sh")"; then
    ok "snapshot start-defaults recorded for shift $SNAPSHOT_ID"
    ns_filemap_start "$WORKSPACE" || :
    ns_punch_list_note "$NS" "$PUNCH" || :
  else
    warn "snapshot none recorded - the gate cannot hold this shift to the list it armed with; Start again, or compose it through Hunt"
  fi
  exit 0
fi

# ------------------------------------------------------------ phase worktree
# After the snapshot and before arming: a shift with shift.isolation worktree gets its own worktree
# and branch, prepared and recorded as its work target. A failure here arms nothing.
if [ "$PHASE" = worktree ]; then
  if [ "$(ns_work_mode "$WORKSPACE" 2>/dev/null)" = artifact ]; then
    ok "worktree not-applicable - artifact mode works in its folder"
    exit 0
  fi
  ISOLATION="$(ns_policy_pref "$WORKSPACE" shift isolation)"
  case "$ISOLATION" in
    '' | none)
      ok "worktree none - the shift works in the work target itself"
      exit 0 ;;
    worktree) ;;
    *)
      refuse "worktree shift.isolation is '$ISOLATION', not none or worktree"
      repair "set shift.isolation in $(ns_layout_name "$NS" rules) to none or worktree, then run Start again"
      exit 1 ;;
  esac
  CHECKOUT="$(ns_owner_work_target "$WORKSPACE")" || {
    refuse "worktree the work target cannot be resolved"
    repair "run Doctor, repair the work target, then run Start again"
    exit 1
  }
  # A linked worktree's own git dir differs from the repository's common one.
  GIT_DIR_ABS="$(cd "$CHECKOUT" 2>/dev/null && cd -P "$(git rev-parse --git-dir 2>/dev/null)" 2>/dev/null && pwd)"
  GIT_COMMON_ABS="$(cd "$CHECKOUT" 2>/dev/null && cd -P "$(git rev-parse --git-common-dir 2>/dev/null)" 2>/dev/null && pwd)"
  if [ -n "$GIT_DIR_ABS" ] && [ "$GIT_DIR_ABS" != "$GIT_COMMON_ABS" ]; then
    ok "worktree host $CHECKOUT - this session already works in its own worktree"
    exit 0
  fi
  SHIFT_ID="$(ns_policy_shift_id "$WORKSPACE" 2>/dev/null)" || SHIFT_ID=""
  if [ -z "$SHIFT_ID" ]; then
    refuse "worktree no shift policy to name the worktree after"
    repair "run the snapshot phase first, then the worktree phase"
    exit 1
  fi
  if KEPT="$(ns_shift_worktree_current "$WORKSPACE")"; then
    if [ "$DRY_RUN" -eq 0 ] && [ "$(ns_shift_worktree_field "$WORKSPACE" shift)" = "$NS_SHIFT_CONTINUED" ] &&
      ! ns_record_set "$(ns_layout_path "$NS" shift-worktree)" shift "$SHIFT_ID"; then
      refuse "worktree the continued shift's worktree record could not take shift $SHIFT_ID"
      repair "check that $(ns_layout_name "$NS" shift-worktree) is writable, then run Start again"
      exit 1
    fi
    if [ -n "${NIGHTSHIFT_RUN-}" ] && ns_layout_helper_field "$NS" "$NIGHTSHIFT_RUN" item >/dev/null; then
      ok "worktree already done - $KEPT was already this helper's worktree"
    fi
    ok "worktree $KEPT branch $(ns_shift_worktree_field "$WORKSPACE" branch) - this shift's worktree, kept"
    exit 0
  fi
  declare WT_RECORD
  ns_layout_set WT_RECORD "$NS" shift-worktree
  # record_worktree <path> <branch> <base> — the run's work target from now on.
  record_worktree() {
    mkdir -p "$(dirname "$WT_RECORD")" &&
      printf 'path=%s\nbranch=%s\nbase=%s\ncheckout=%s\nshift=%s\n' "$1" "$2" "$3" "$CHECKOUT" "$SHIFT_ID" >"$WT_RECORD.$$" &&
      mv "$WT_RECORD.$$" "$WT_RECORD"
  }
  ROOT="$(ns_policy_pref "$WORKSPACE" shift worktreeRoot)"
  [ -n "$ROOT" ] || ROOT=.nightshift/worktrees
  case "$ROOT" in /*) ;; *) ROOT="$WORKSPACE/$ROOT" ;; esac
  WT="$ROOT/$SHIFT_ID"
  # A run that names its branch works on it: in the checkout itself when the checkout is on it,
  # otherwise in a new worktree of it, made from the remote's default branch (or HEAD) when the branch
  # does not exist yet. Git refuses a branch another worktree holds, and its message is the refusal.
  CHOSEN=""
  if ns_layout_set BRANCH_RECORD "$NS" run-branch 2>/dev/null && [ -f "$BRANCH_RECORD" ]; then
    IFS= read -r CHOSEN <"$BRANCH_RECORD" || CHOSEN=""
  fi
  NEW_BRANCH=1
  REUSE=0
  # next_free_path <path> — that path, or the first path-N nothing already occupies.
  next_free_path() {
    local base="$1" candidate="$1" n=2
    while [ -e "$candidate" ] || [ -L "$candidate" ]; do
      candidate="${base}-${n}"
      n=$((n + 1))
      [ "$n" -le 1000 ] || return 1
    done
    printf '%s' "$candidate"
  }
  # next_free_branch <name> — that branch, or the first name-N the checkout does not have.
  next_free_branch() {
    local base="$1" candidate="$1" n=2
    while git -C "$CHECKOUT" show-ref --verify --quiet "refs/heads/$candidate"; do
      candidate="${base}-${n}"
      n=$((n + 1))
      [ "$n" -le 1000 ] || return 1
    done
    printf '%s' "$candidate"
  }
  # worktree_on_branch <path> <branch> — a real directory whose checkout is that branch.
  # A prepare that failed leaves one; the next run of this phase prepares it again.
  worktree_on_branch() {
    [ -d "$1" ] && [ ! -L "$1" ] || return 1
    git -C "$1" rev-parse --is-inside-work-tree >/dev/null 2>&1 || return 1
    [ "$(git -C "$1" symbolic-ref --quiet --short HEAD 2>/dev/null)" = "$2" ]
  }
  # note_taken <detail> — the name was taken. Say so, and record it except on a dry run.
  note_taken() {
    warn "worktree $1"
    [ "$DRY_RUN" -eq 1 ] || ns_shift_log "$NS" "worktree: $1"
  }
  # A helper run works one item of its parent on a branch of its own, made from the commit the
  # parent's worktree stands on now, so it starts from everything the parent has committed.
  HELPER_ITEM=""
  if [ -n "${NIGHTSHIFT_RUN-}" ] && HELPER_ITEM="$(ns_layout_helper_field "$NS" "$NIGHTSHIFT_RUN" item)"; then
    HELPER_PARENT="$(ns_layout_helper_field "$NS" "$NIGHTSHIFT_RUN" parent)"
    PARENT_WT="$(NIGHTSHIFT_RUN="$HELPER_PARENT" ns_work_target "$WORKSPACE" 2>/dev/null)" || PARENT_WT=""
    PARENT_BRANCH="$(git -C "$PARENT_WT" symbolic-ref --quiet --short HEAD 2>/dev/null)" || PARENT_BRANCH=""
    BASE="$(git -C "$PARENT_WT" rev-parse HEAD 2>/dev/null)" || BASE=""
    if [ -z "$PARENT_WT" ] || [ -z "$PARENT_BRANCH" ] || [ -z "$BASE" ]; then
      refuse "worktree the parent run $HELPER_PARENT has no worktree on a branch to start a helper from"
      repair "start the helper from a run that works in its own worktree"
      exit 1
    fi
    # A reviewer of the item reads a snapshot of its own, beside any helper that worked it.
    if [ "$(ns_layout_helper_field "$NS" "$NIGHTSHIFT_RUN" role 2>/dev/null)" = review ]; then
      BRANCH="$PARENT_BRANCH-review-$HELPER_ITEM"
      WT="$WT-review-$HELPER_ITEM"
    else
      BRANCH="$PARENT_BRANCH-helper-$HELPER_ITEM"
      WT="$WT-$HELPER_ITEM"
    fi
    # The branch or the checkout is already the one this step would make. A path that
    # exists and is not that branch is a different checkout, so it still fails.
    if worktree_on_branch "$WT" "$BRANCH"; then
      REUSE=1
      NEW_BRANCH=0
      ok "worktree already done - $WT is already on $BRANCH"
    elif git -C "$CHECKOUT" show-ref --verify --quiet "refs/heads/$BRANCH"; then
      if [ -e "$WT" ] || [ -L "$WT" ]; then
        refuse "worktree $BRANCH or $WT already exists"
        repair "a helper on item $HELPER_ITEM already has a checkout at that path that is not its branch; leave that checkout as it is"
        exit 1
      fi
      NEW_BRANCH=0
      ok "worktree already done - branch $BRANCH already exists"
    elif [ -e "$WT" ] || [ -L "$WT" ]; then
      refuse "worktree $BRANCH or $WT already exists"
      repair "a helper on item $HELPER_ITEM already has a checkout at that path that is not its branch; leave that checkout as it is"
      exit 1
    fi
  elif [ -n "$CHOSEN" ]; then
    BRANCH="$CHOSEN"
    if [ "$(git -C "$CHECKOUT" symbolic-ref --quiet --short HEAD 2>/dev/null)" = "$BRANCH" ]; then
      ok "worktree none - the run works on $BRANCH in the checkout itself"
      exit 0
    fi
    if git -C "$CHECKOUT" show-ref --verify --quiet "refs/heads/$BRANCH"; then
      NEW_BRANCH=0
      BASE="$(git -C "$CHECKOUT" rev-parse "refs/heads/$BRANCH" 2>/dev/null)" || BASE=""
    else
      BASE="$(git -C "$CHECKOUT" rev-parse --verify --quiet "refs/remotes/origin/HEAD^{commit}" 2>/dev/null)" ||
        BASE="$(git -C "$CHECKOUT" rev-parse HEAD 2>/dev/null)" || BASE=""
    fi
    if [ -e "$WT" ] || [ -L "$WT" ]; then
      if worktree_on_branch "$WT" "$BRANCH"; then
        # This phase already made it. Prepare it again; do not take another name.
        REUSE=1
        NEW_BRANCH=0
      else
        OLD_WT="$WT"
        WT="$(next_free_path "$WT")" || {
          refuse "worktree $OLD_WT already exists"
          repair "free a name beside that folder without removing it, then run Start again"
          exit 1
        }
        note_taken "$OLD_WT already exists - using $WT on $BRANCH and leaving the old work in place"
      fi
    fi
  else
    NAME="$(ns_shift_name "$PUNCH" 2>/dev/null | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9]\{1,\}/-/g; s/^-//; s/-$//' | cut -c1-40)"
    BRANCH="shift/$(date +%Y-%m-%d)-${NAME:-${SHIFT_ID:0:8}}"
    BASE="$(git -C "$CHECKOUT" rev-parse HEAD 2>/dev/null)" || BASE=""
    # A name another shift already uses stays. The next free suffix is this shift's.
    # A worktree this phase already made, on the branch it would use, is prepared again.
    if worktree_on_branch "$WT" "$BRANCH"; then
      REUSE=1
      NEW_BRANCH=0
      MERGED="$(git -C "$CHECKOUT" merge-base HEAD "$BRANCH" 2>/dev/null)" || MERGED=""
      [ -n "$MERGED" ] && BASE="$MERGED"
    elif git -C "$CHECKOUT" show-ref --verify --quiet "refs/heads/$BRANCH" || [ -e "$WT" ] || [ -L "$WT" ]; then
      OLD_BRANCH="$BRANCH"
      OLD_WT="$WT"
      BRANCH_TAKEN=0
      PATH_TAKEN=0
      if git -C "$CHECKOUT" show-ref --verify --quiet "refs/heads/$BRANCH"; then
        BRANCH_TAKEN=1
        BRANCH="$(next_free_branch "$OLD_BRANCH")" || {
          refuse "worktree $OLD_BRANCH or $OLD_WT already exists"
          repair "that branch may hold another shift's work: name this shift differently on the punch list's title line, then run Start again"
          exit 1
        }
      fi
      if [ -e "$OLD_WT" ] || [ -L "$OLD_WT" ]; then
        PATH_TAKEN=1
        WT="$(next_free_path "$OLD_WT")" || {
          refuse "worktree $OLD_BRANCH or $OLD_WT already exists"
          repair "that branch may hold another shift's work: name this shift differently on the punch list's title line, then run Start again"
          exit 1
        }
      fi
      if [ "$BRANCH_TAKEN" -eq 1 ] && [ "$PATH_TAKEN" -eq 1 ]; then
        note_taken "$OLD_BRANCH or $OLD_WT already exists - using $WT on $BRANCH and leaving the old work in place"
      elif [ "$BRANCH_TAKEN" -eq 1 ]; then
        note_taken "$OLD_BRANCH already exists - using $WT on $BRANCH and leaving the old work in place"
      else
        note_taken "$OLD_WT already exists - using $WT on $BRANCH and leaving the old work in place"
      fi
    fi
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    if [ "$REUSE" -eq 1 ]; then
      ok "worktree dry-run - would reuse $WT on $BRANCH"
    else
      ok "worktree dry-run - would add $WT on $BRANCH"
    fi
    exit 0
  fi
  if [ "$REUSE" -eq 0 ]; then
    if [ "$NEW_BRANCH" -eq 1 ]; then
      ADD_ARGS=(worktree add -q -b "$BRANCH" "$WT" "$BASE")
    else
      ADD_ARGS=(worktree add -q "$WT" "$BRANCH")
    fi
    if ! ADDED="$(mkdir -p "$ROOT" && git -C "$CHECKOUT" "${ADD_ARGS[@]}" 2>&1)"; then
      refuse "worktree git could not add $WT on $BRANCH from $CHECKOUT: $(printf '%s' "$ADDED" | tail -n 1)"
      repair "check that $CHECKOUT has a commit and that git worktree add works there, then run Start again"
      exit 1
    fi
  fi
  # undo_worktree — take back a worktree this phase just made, and the branch when it made that
  # too. A reused worktree already holds whatever the last prepare wrote, so it stays.
  undo_worktree() {
    [ "$REUSE" -eq 0 ] || return 0
    git -C "$CHECKOUT" worktree remove --force "$WT" >/dev/null 2>&1
    [ "$NEW_BRANCH" -eq 0 ] || git -C "$CHECKOUT" branch -D "$BRANCH" >/dev/null 2>&1
  }
  COPY_IN="$(ns_policy_pref "$WORKSPACE" shift copyIn)"
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    case "/$entry/" in
      */../* | //*)
        warn "worktree copyIn entry $entry leaves the work target - not copied"
        continue ;;
    esac
    if [ ! -f "$CHECKOUT/$entry" ] || [ -L "$CHECKOUT/$entry" ]; then
      warn "worktree copyIn entry $entry is not a regular file in $CHECKOUT - not copied"
      continue
    fi
    if ! { mkdir -p "$(dirname "$WT/$entry")" && cp -p "$CHECKOUT/$entry" "$WT/$entry"; }; then
      undo_worktree
      refuse "worktree could not copy $entry into $WT"
      repair "check the copyIn entry and the folder's permissions, then run Start again"
      exit 1
    fi
  done < <(ns_json_string_list "$COPY_IN")
  PREPARE="$(ns_policy_pref "$WORKSPACE" shift prepare)"
  if [ -n "$PREPARE" ]; then
    PREPARE_OUT="$( (cd "$WT" && sh -c "$PREPARE") 2>&1)"
    PREPARE_RC=$?
    if [ "$PREPARE_RC" -ne 0 ]; then
      # The worktree and its branch stay. The next run of this phase prepares them again.
      refuse "worktree prepare exited $PREPARE_RC in $WT: $(printf '%s' "$PREPARE_OUT" | tail -n 3 | tr '\n' ' ')"
      repair "read the output above, fix the failure in $WT, then run the worktree phase again; nothing was armed"
      exit 1
    fi
  fi
  if ! record_worktree "$WT" "$BRANCH" "$BASE"; then
    rm -f "$WT_RECORD.$$"
    undo_worktree
    refuse "worktree could not record $WT"
    repair "check that .nightshift/ is writable, then run Start again"
    exit 1
  fi
  ok "worktree $WT branch $BRANCH from ${BASE:0:7} - work there; the owner's checkout stays untouched"
  exit 0
fi

# ------------------------------------------------------------ state version
STATE_KIND="$(ns_state_kind "$WORKSPACE")"
case "$STATE_KIND" in
  current)
    ok "state-version $(ns_state_version "$WORKSPACE" || true) ($STATE_KIND)" ;;
  legacy)
    STATE_VER="$(ns_state_version "$WORKSPACE" || true)"
    ok "state-version $STATE_VER ($STATE_KIND)"
    warn "state-version $STATE_VER $(ns_state_layout_note "$STATE_VER") - Doctor offers the move to version $NS_STATE_VERSION, previewed by ns migrate-state and made only with --apply" ;;
  *)
    refuse "state-version $(ns_state_refuse_message "$STATE_KIND")"
    repair "Setup or Doctor repairs the marker with migrate-state; Start never writes it" ;;
esac

# ------------------------------------------------------------- plan room
# Planning ends only by the owner's hand. The owner's /nightshift:start clears the room before this
# runs, so a room still open here means Start was not typed by the owner.
if ns_plan_room_open "$NS"; then
  PLAN_BOUND="$(ns_plan_room_line "$NS" 1)"
  refuse "plan-room the plan room is open${PLAN_BOUND:+, bound to conversation $PLAN_BOUND}, and a shift never arms over it"
fi

# Finished runs and helper runs are not a choice. One run with open work is that run: name it and
# continue, so the checks below read it. Several are listed and refused before anything is touched.
# A run the caller already named skips this block.
if [ "$REFUSED" -eq 0 ] && [ -z "${NIGHTSHIFT_RUN:-}" ] && ns_layout_per_run "$NS" punch-list; then
  declare run_punch
  RUN_FACTS=()
  OPEN_COUNT=0
  OPEN_RUN=""
  while IFS= read -r run; do
    [ -n "$run" ] || continue
    if ns_layout_helper_field "$NS" "$run" parent >/dev/null; then continue; fi
    NIGHTSHIFT_RUN="$run" ns_layout_set run_punch "$NS" punch-list
    run_open=0
    if [ -f "$run_punch" ] && [ ! -L "$run_punch" ]; then
      run_open="$(ns_open_boxes "$run_punch")" || run_open=0
    fi
    [ "$run_open" -eq 0 ] && continue
    run_state="$(NIGHTSHIFT_RUN="$run" ns_status_run_state "$NS")"
    RUN_FACTS+=("run $run: $run_state, $run_open open")
    OPEN_COUNT=$((OPEN_COUNT + 1))
    OPEN_RUN="$run"
  done <<RUNS
$(ns_layout_runs "$NS")
RUNS
  if [ "$OPEN_COUNT" -gt 1 ]; then
    for run_fact in "${RUN_FACTS[@]}"; do ok "$run_fact"; done
    refuse "run-selection named runs have open work; choose a run before arming"
    exit 1
  fi
  if [ "$OPEN_COUNT" -eq 1 ]; then
    NIGHTSHIFT_RUN="$OPEN_RUN"
    export NIGHTSHIFT_RUN
    ok "${RUN_FACTS[0]}"
    bind_layout_paths
  fi
fi

# --------------------------------------------------------- work mode/target
WORK_MODE=""
if WORK_MODE="$(ns_work_mode "$WORKSPACE" 2>/dev/null)"; then
  ok "work-mode $WORK_MODE"
  if [ ! -s "$WORK_MODE_FILE" ]; then
    proposed="$(ns_propose_work_mode "$WORKSPACE" 2>/dev/null)" || proposed=""
    if [ "$proposed" = artifact ]; then
      refuse "work-mode unset and Setup would propose artifact"
      repair "run Setup to record artifact mode; never git init a notes folder to make it a repository"
    fi
  fi
  if [ "$WORK_MODE" = artifact ]; then
    recv="$(ns_receipts_dir "$WORKSPACE")"
    if { [ -e "$recv" ] || [ -L "$recv" ]; } && ! ns_receipts_usable_dir "$WORKSPACE" >/dev/null; then
      refuse "receipts artifact receipts path exists but is not a usable directory"
      repair "replace $recv with a real directory so receipts can land"
    fi
  fi
else
  WORK_MODE=""
  refuse "work-mode malformed - the site is unusable until Setup rewrites it"
  repair "run Setup to record repository or artifact as one word"
fi

WORK_TARGET_OK=0
if WORK_TARGET="$(ns_work_target "$WORKSPACE" 2>/dev/null)"; then
  WORK_TARGET_OK=1
  ok "work-target $WORK_TARGET"
  if [ "$DRY_RUN" -eq 0 ]; then
    ns_ensure_work_target_link "$WORKSPACE" || true
  fi
else
  rc=$?
  WORK_TARGET="$WORKSPACE"
  if [ "$rc" -eq 3 ]; then
    refuse "work-target resolves to a disposable scratch path"
    repair "open the project from a persistent folder or Git repository, then run Setup there"
  elif [ "$rc" -eq 2 ]; then
    refuse "work-target cannot be resolved from $WORKSPACE - several child repositories hold one"
    repair "run Setup to record one work target; several child repositories make the choice ambiguous and Nightshift never guesses"
  elif [ ! -e "$WORK_TARGET_FILE" ] && [ ! -L "$WORK_TARGET_FILE" ]; then
    refuse "work-target no Git repository at $WORKSPACE or in one immediate child folder, and none is recorded"
    repair "open the project from its Git checkout, or link the workspace where the shift lives with ns link-workspace; run Setup here only to start a new site"
  else
    refuse "work-target cannot be resolved from $WORKSPACE - the recorded target is not a usable folder"
    repair "run Setup to record the work target again"
  fi
fi

# A shift with no worktree of its own works beside whatever the owner left uncommitted. Read-only:
# the count is reported, the tree is never touched, and the shift still arms.
if [ "$WORK_TARGET_OK" -eq 1 ] && [ "$WORK_MODE" = repository ]; then
  ISOLATION_NOW="$(ns_policy_pref "$WORKSPACE" shift isolation)"
  if [ -z "$ISOLATION_NOW" ] || [ "$ISOLATION_NOW" = none ]; then
    if TREE_STATUS="$(git -C "$WORK_TARGET" status --porcelain -- . ':(exclude).nightshift' ':(exclude).nightshift-link' 2>/dev/null)"; then
      TREE_UNTRACKED="$(printf '%s\n' "$TREE_STATUS" | grep -c '^??')" || TREE_UNTRACKED=0
      TREE_MODIFIED="$(printf '%s\n' "$TREE_STATUS" | grep -c '^[^?]')" || TREE_MODIFIED=0
      if [ "$TREE_MODIFIED" -eq 0 ] && [ "$TREE_UNTRACKED" -eq 0 ]; then
        ok "tree clean - no uncommitted changes in $WORK_TARGET"
      else
        warn "tree $TREE_MODIFIED modified and $TREE_UNTRACKED untracked path(s) in $WORK_TARGET while shift.isolation is none - the shift works beside them"
      fi
    fi
  fi
fi

# ---------------------------------------------------- one shift, one agent
LEASE_STATE=absent
if [ -e "$LEASE" ] || [ -L "$LEASE" ]; then
  if ns_lease_valid "$NS"; then
    LEASE_STATE=valid
  else
    LEASE_STATE=malformed
    refuse "lease malformed - ownership cannot be proven, so this is unowned state"
    repair "issue STOP, then run ns stop-shift in a terminal and start again; never edit or delete .shift-lease by hand"
    # The owner runs this themselves, in a terminal, after STOP. Never from the blocked session.
    repair "if the lease is still unowned after that, reset it yourself with: bash -c '. \"\$NIGHTSHIFT_PLUGIN_ROOT/lib/lib.sh\"; ns_lease_reset_stale \"\$NIGHTSHIFT_WORKSPACE/.nightshift\"' - a false result is a refusal, not permission to delete the lease directly"
  fi
fi

SESSION_LIVE=0
SESSION_UNKNOWN=0
SITE_PAUSED=0
ns_site_paused "$NS" && SITE_PAUSED=1
if ns_session_present "$NS"; then
  s_pid="$(ns_session_line "$NS" 3 | tr -d '[:space:]')"
  s_start="$(ns_session_line "$NS" 4)"
  s_host="$(ns_session_host "$NS")"
  case "$s_pid" in
    '' | *[!0-9]*) ;;
    *)
      ns_recorded_process "$s_pid" "$s_start"
      case "$?" in
        0) SESSION_LIVE=1 ;;
        1) ;;
        *) SESSION_UNKNOWN=1 ;;
      esac
      ;;
  esac
  if [ "$SITE_PAUSED" -eq 0 ] && [ "$SESSION_LIVE" -eq 1 ]; then
    refuse "session an agent is already working this punch list on $s_host"
    repair "ask Nightshift for status, or pause it with ns stop-shift before starting a second shift"
    repair "if that shift is already stopped, clear the leftover session with ns reset-shift"
  elif [ "$SITE_PAUSED" -eq 0 ] && [ "$SESSION_UNKNOWN" -eq 1 ]; then
    refuse "session process-evidence-unavailable - a pid that kill -0 cannot classify is not a dead session"
    repair "run Start from a shell that can see the recorded process, or pause the shift with ns stop-shift"
    repair "if that shift is already stopped, clear the leftover session with ns reset-shift"
  fi
fi

if [ "$SITE_PAUSED" -eq 0 ] && [ "$LEASE_STATE" = valid ] && ns_lease_pid_live "$NS"; then
  refuse "lease a live process holds generation $NS_LEASE_GENERATION of this shift"
  repair "wait for that worker to exit, or pause the shift with ns stop-shift"
  repair "if that shift is already stopped, clear the leftover session with ns reset-shift"
fi

if [ "$(ns_reason_code "$NS")" = clock-out-failed ] && [ "$LEASE_STATE" = valid ] && [ -z "$NS_LEASE_NONCE" ]; then
  warn "lease terminal clock-out failed without releasing the shift - reopen the recorded conversation rather than resetting the lease"
fi

OPEN=0
TICKED=0
if [ -f "$PUNCH" ] && [ ! -L "$PUNCH" ]; then
  OPEN="$(ns_open_boxes "$PUNCH")"
  TICKED="$(ns_ticked_boxes "$PUNCH")"
fi

WATCHMAN_LIVE=0
if [ -f "$WATCHMAN_PID" ] && [ ! -L "$WATCHMAN_PID" ]; then
  w_fields="$(ns_watchman_pidfile_read "$WATCHMAN_PID" 2>/dev/null || true)"
  w_pid="${w_fields%%$'\t'*}"
  w_fields="${w_fields#*$'\t'}"
  w_start="${w_fields%%$'\t'*}"
  case "$w_pid" in
    '' | *[!0-9]*) ;;
    *) ns_recorded_process "$w_pid" "$w_start" && WATCHMAN_LIVE=1 ;;
  esac
fi
if [ "$WATCHMAN_LIVE" -eq 1 ] && [ -f "$ARMED" ] && [ "$OPEN" -gt 0 ]; then
  refuse "watchman a live watchman is recovering this shift, including between recovery attempts"
  repair "ask Nightshift for status, or pause it with ns stop-shift; never kill that watchman as stale"
  # The panic form when the helper cannot be run: it only writes the marker, so the watchman stands
  # down at its next Stop event rather than immediately.
  repair "if you cannot run that, write the marker yourself with: touch \"$STOP\" - the watchman then stands down at its next Stop event"
fi

[ "$REFUSED" -eq 0 ] || exit 1

# ------------------------------------------- cross-host handoff, then reset
if [ "$LEASE_STATE" = valid ]; then
  ns_fence_check "$NS" >/dev/null 2>&1
  case "$?" in
    0) ok "fence takeover allowed - the prior worker is fenced and no duplicate is live" ;;
    1)
      refuse "fence the on-disk fence does not permit takeover"
      repair "pause the shift with ns stop-shift, then start again" ;;
    *)
      refuse "fence the on-disk fence is missing or unreadable"
      repair "pause the shift with ns stop-shift, then start again" ;;
  esac
else
  ok "fence no prior worker to fence"
fi

[ "$REFUSED" -eq 0 ] || exit 1

# A paused shift with a spent deadline never gets a silent new budget.
CONTROL_REASON="$(ns_control_start_refuse_reason "$NS")"
if [ -n "$CONTROL_REASON" ]; then
  refuse "control a paused shift with an expired deadline does not get a silent new budget"
  repair "run Reset then Start, or write the new UNIX epoch yourself; never clear STOP and never invent a time budget"
  exit 1
fi

# run_finished — status 0 when the preflight is bound to a run that has ended and whose list
# has no open item and no stopped item. An absent list has neither. The run's ending marker
# is what Archive files from, so the marker clean-up and the usage hand-over leave its files
# as they are. A workspace that keeps a single shift is unchanged by this check.
run_finished() {
  local open=0 stopped=0 bound=""
  [ "$DRY_RUN" -eq 0 ] || return 1
  ns_layout_per_run "$NS" punch-list || return 1
  ns_layout_run_set bound "$NS" || return 1
  [ -n "$bound" ] || return 1
  [ -f "$ENDED" ] && [ ! -L "$ENDED" ] || return 1
  if [ -L "$PUNCH" ] || { [ -e "$PUNCH" ] && [ ! -f "$PUNCH" ]; }; then
    return 1
  fi
  if [ -f "$PUNCH" ]; then
    open="$(ns_open_boxes "$PUNCH" 2>/dev/null)" || return 1
    stopped="$(ns_stopped_boxes "$PUNCH" 2>/dev/null)" || return 1
  fi
  [ "$open" -eq 0 ] && [ "$stopped" -eq 0 ]
}

KEEP_FINISHED=0
if run_finished; then
  KEEP_FINISHED=1
fi
if [ "$DRY_RUN" -eq 0 ] && [ "$KEEP_FINISHED" -eq 0 ]; then
  if ! ns_control_stop_watchman "$NS" >/dev/null; then
    refuse "watchman a recorded watchman pid could not be verified, so it was left running"
    repair "pause the shift with ns stop-shift, then start again"
    exit 1
  fi
  # The folder the last shift filed into, read before its ending marker is cleared: an oversized
  # journal joins it below.
  ENDED_GROUP="$(ns_archive_group_if_claimed "$WORKSPACE" "$(ns_ended_field "$WORKSPACE" shiftId)")"
  # The last sign of work, read before its marker is cleared: where an interrupted shift's gap began.
  LAST_ACTIVITY="$(ns_pulse_epoch "$NS")"
  WAS_ARMED=0
  [ -f "$ARMED" ] && WAS_ARMED=1
  CLEARED=""
  for key in stop stall notified ended session-end pulse mint-failed session armed watchman-tick lock idle-watch; do
    ns_layout_set marker "$NS" "$key"
    # shellcheck disable=SC2154 # assigned by name by the layout helper
    if [ -e "$marker" ] || [ -L "$marker" ]; then
      CLEARED="${CLEARED}${CLEARED:+ }${marker##*/}"
    fi
  done
  # _ns_preflight_usage_handover <keep|aside> <shift-id> — copy or move the live readings.
  # A failure leaves the command's own error on standard error and warns with its first line.
  _ns_preflight_usage_handover() {
    local kind="$1" id="$2" err dest first verb
    err="$(mktemp)"
    if [ "$kind" = keep ]; then
      dest="$(ns_usage_snapshot "$NS" "$id" 2>"$err")" || dest=""
      verb=kept
    else
      dest="$(ns_usage_retire "$NS" "$id" 2>"$err")" || dest=""
      verb="set aside"
    fi
    if [ -s "$err" ]; then
      cat "$err" >&2
      if [ -z "$dest" ]; then
        first="$(head -n 1 "$err")"
        warn "usage readings of shift $id could not be $verb - $first"
      fi
    fi
    rm -f "$err"
    HANDOVER="$dest"
  }
  # Accounting follows the work. A shift that finished its list has its readings set aside, so the
  # next list starts clean. One that stopped, reached quitting time, died or was reset with items
  # still open is continued, and an open item keeps the time and tokens already spent on it: the
  # readings stay live, and an ended shift gets its own copy for its archive. The gap since its last
  # work is recorded as a pause unless one already covers it, so the timeline shows where it broke
  # off.
  OPEN_NOW=0
  [ -f "$PUNCH" ] && OPEN_NOW="$(ns_open_boxes "$PUNCH")"
  CONTINUED=0
  if [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; then
    if [ "${OPEN_NOW:-0}" -gt 0 ]; then
      CONTINUED=1
      _ns_preflight_usage_handover keep "$(ns_ended_field "$WORKSPACE" shiftId)"
      KEPT_USAGE="$HANDOVER"
      [ -z "$KEPT_USAGE" ] || CLEARED="${CLEARED}${CLEARED:+ }usage=>${KEPT_USAGE##*/}"
    else
      _ns_preflight_usage_handover aside "$(ns_ended_field "$WORKSPACE" shiftId)"
      RETIRED_USAGE="$HANDOVER"
      [ -z "$RETIRED_USAGE" ] || CLEARED="${CLEARED}${CLEARED:+ }usage->${RETIRED_USAGE##*/}"
    fi
  elif { [ -f "$STOP" ] && [ ! -L "$STOP" ]; } || [ "$WAS_ARMED" -eq 1 ]; then
    CONTINUED=1
  elif [ "${OPEN_NOW:-0}" -gt 0 ] && ns_usage_carries_open "$NS" "$PUNCH"; then
    # A Reset leaves no marker behind, but an open item the readings already charged is the same
    # work going on.
    CONTINUED=1
  else
    _ns_preflight_usage_handover aside "$(ns_ended_field "$WORKSPACE" shiftId)"
    RETIRED_USAGE="$HANDOVER"
    [ -z "$RETIRED_USAGE" ] || CLEARED="${CLEARED}${CLEARED:+ }usage->${RETIRED_USAGE##*/}"
  fi
  LAST_PAUSE="$(ns_usage_last_pause "$NS")"
  if [ "$CONTINUED" -eq 1 ] && [ -d "$(ns_usage_dir "$NS")" ] && [ -n "$LAST_ACTIVITY" ] &&
    [ "$LAST_ACTIVITY" -gt "${LAST_PAUSE:-0}" ]; then
    ns_usage_pause "$NS" "the shift broke off here and Start resumed it" "$LAST_ACTIVITY" && LAST_PAUSE="$LAST_ACTIVITY"
  fi
  if [ "$CONTINUED" -eq 1 ] && [ "${OPEN_NOW:-0}" -gt 0 ] &&
    ! { ns_control_load_usage_gate && ns_gate_usage_start "$NS" "$WORKSPACE" "$PUNCH" "$LAST_PAUSE"; }; then
    warn 'usage the accounting baseline for this Start could not be recorded'
  fi
  # A continued shift resumes with the policy it ran with: clock-out filed it with the ending
  # marker's shift, and it comes back as the live one before that marker is cleared.
  if [ "$CONTINUED" -eq 1 ] && [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; then
    RESTORED_FROM="$(ns_policy_restore_continued "$WORKSPACE" "$(ns_ended_field "$WORKSPACE" shiftId)")"
    case "$?" in
      0) ok "policy the continued shift resumes with the policy it ran with, from ${RESTORED_FROM#"$WORKSPACE"/}" ;;
      2) warn "policy the continued shift's filed policy could not be brought back; this Start records start-defaults" ;;
    esac
  fi
  # A continued shift keeps the worktree, branch and file map it started; its ending marker, which
  # named them, is cleared below.
  if [ "$CONTINUED" -eq 1 ] && ! ns_shift_carry "$WORKSPACE"; then
    warn 'worktree the continued shift could not keep its worktree record; the worktree step names what to do'
  fi
  ns_control_drop "$STOP"
  ns_control_drop_runtime_markers "$NS"
  if ns_control_deadline_passed "$NS"; then
    ns_control_drop "$DEADLINE"
    CLEARED="${CLEARED}${CLEARED:+ }deadline"
  fi
  # The markers Start writes next land where the layout keeps them.
  ns_layout_parent "$NS" armed || :
  ok "markers ${CLEARED:-none}"
  ok "lease reset"
elif [ "$KEEP_FINISHED" -eq 1 ]; then
  ok "markers kept"
else
  ok "markers dry-run"
  ok "lease dry-run"
fi

# ------------------------------------------------------------------- rules
RULES_RC=0
RULES_REASON="$(ns_rules_check "$WORKSPACE")" || RULES_RC=$?
case "$RULES_RC" in
  0) ok "rules readable" ;;
  3)
    # A missing file is the shipped template. A broken file is still a refusal: nothing is
    # half-applied over bytes that did not read.
    TEMPLATE="$_here/../config/nightshift-rules-template.json"
    if [ -L "$RULES" ] || [ -e "$RULES" ]; then
      refuse "rules rules.json is missing"
      repair "run Setup and accept the shipped rules template"
    elif [ "$DRY_RUN" -eq 1 ]; then
      warn "rules rules.json is missing - would write it from the shipped template"
    elif [ -f "$TEMPLATE" ] && [ ! -L "$TEMPLATE" ] && mkdir -p "$(dirname "$RULES")" && cp "$TEMPLATE" "$RULES" &&
      RULES_REASON="$(ns_rules_check "$WORKSPACE")"; then
      RULES_RC=0
      warn "rules rules.json is missing - wrote it from the shipped template"
      ns_shift_log "$NS" "rules: rules.json was missing - wrote it from the shipped template"
      ok "rules readable"
    else
      rm -f "$RULES"
      refuse "rules rules.json is missing"
      repair "run Setup and accept the shipped rules template"
    fi
    ;;
  *)
    refuse "rules rules.json is not the accepted shape: ${RULES_REASON:-unreadable}"
    repair "fix that named reason in $RULES or re-run Setup; never half-apply a broken file" ;;
esac

# The member settings the run selected are checked again at every Start: the file may have changed
# in Git since the run took it.
if [ "$RULES_RC" -eq 0 ] && ns_layout_set MEMBER_RECORD "$NS" member-settings 2>/dev/null && [ -f "$MEMBER_RECORD" ]; then
  IFS= read -r MEMBER_NAME <"$MEMBER_RECORD" || MEMBER_NAME=""
  MEMBER_PROBLEMS="$(ns_member_settings_problems "$WORKSPACE" "$MEMBER_NAME")"
  if [ -n "$MEMBER_PROBLEMS" ]; then
    refuse "settings $MEMBER_NAME cannot be used for this run"
    printf '%s\n' "$MEMBER_PROBLEMS" | sed 's/^/explain /'
    repair "fix settings/$MEMBER_NAME.json"
  else
    ok "settings settings/$MEMBER_NAME.json over the team's rules.json"
  fi
fi

if [ "$RULES_RC" -eq 0 ]; then
  WATCH_MINUTES="$(rule "$WORKSPACE" watchMinutes "${NIGHTSHIFT_WATCH:-}")"
  case "$WATCH_MINUTES" in '' | *[!0-9]*) WATCH_MINUTES=0 ;; esac
  if [ "$WATCH_MINUTES" -gt 0 ]; then
    ok "watch-minutes $WATCH_MINUTES"
    for key in watchRetrySeconds revivalPrompt freshRevivalPrompt; do
      case "$key" in
        watchRetrySeconds) value="$(rule "$WORKSPACE" "$key" "${NIGHTSHIFT_WATCH_RETRY:-}")" ;;
        revivalPrompt) value="$(ns_expand_injected_paths "$WORKSPACE" "$(rule "$WORKSPACE" "$key" "${NIGHTSHIFT_REVIVAL_PROMPT:-}")")" ;;
        *) value="$(ns_expand_injected_paths "$WORKSPACE" "$(rule "$WORKSPACE" "$key" "${NIGHTSHIFT_FRESH_PROMPT:-}")")" ;;
      esac
      if [ -z "$value" ]; then
        refuse "rules $key is empty, so the watchman would refuse to arm"
        repair "restore $key from the shipped rules template with Setup"
      fi
    done
  else
    ok "watch-minutes 0 (watchman disarmed)"
  fi

  # New knobs: the shipped template's top-level keys and its three native question-tool
  # entries. A key the template has and the file lacks means a plugin update brought a knob
  # nobody has reviewed. Start names it once and never adds it.
  NEW_KEYS=""
  TEMPLATE="$_here/../config/nightshift-rules-template.json"
  if [ -f "$TEMPLATE" ]; then
    present="$(ns_rules_keys "$RULES" 2>/dev/null || true)"
    for key in $(ns_rules_keys "$TEMPLATE" 2>/dev/null || true); do
      case "
$present
" in
        *"
$key
"*) ;;
        *) NEW_KEYS="${NEW_KEYS}${NEW_KEYS:+ }$key" ;;
      esac
    done
  fi
  for tool in AskUserQuestion request_user_input AskQuestion; do
    case "$(ns_rules_tool_state "$RULES" "$tool")" in
      allow | deny) ;;
      *)
        warn "rules toolDeny.$tool has no explicit policy and must be repaired with Setup before that ask tool can run; a non-empty value denies, an empty value allows" ;;
    esac
  done
  [ -z "$NEW_KEYS" ] || warn "rules a plugin update brought knobs this file lacks: $NEW_KEYS - review them with Setup; Start never adds them"
fi

# ----------------------------------------------------------- provisioning
if [ -e "$PROVISION_TXN" ] || [ -L "$PROVISION_TXN" ]; then
  PROVISION_TAB="$(printf '\t')"
  PROVISION_LINE=""
  if [ -x "$_here/provision-recover.sh" ]; then
    PROVISION_LINE="$("$_here/provision-recover.sh" --project "$WORKSPACE" --diagnose 2>/dev/null)" || PROVISION_LINE=""
  fi
  if [ -n "$PROVISION_LINE" ] && [ "${PROVISION_LINE%%"$PROVISION_TAB"*}" = provable ]; then
    ok "provision an interrupted install is proven recovered"
  else
    refuse "provision an interrupted install cannot be proven recovered"
    repair "$(ns_layout_name "$NS" provision-transaction) and $(ns_layout_name "$NS" provision-baseline)/, restore by hand or run ns provision rollback after fixing the target, then Start again"
  fi
else
  ok "provision none pending"
fi

# ---------------------------------------------------------- tonight's policy
# aside_policy — move the live snapshot beside itself under a dated name. Prints the new path.
# A symlink stays where it is: moving it is a person's call. Status 1 when nothing moved.
aside_policy() {
  local stamp base dest n=2
  [ -f "$POLICY" ] && [ ! -L "$POLICY" ] || return 1
  stamp="$(date +%Y-%m-%dT%H%M%S)"
  base="${POLICY%/*}/shift-policy.${stamp}"
  dest="${base}.json"
  while [ -e "$dest" ] || [ -L "$dest" ]; do
    dest="${base}-${n}.json"
    n=$((n + 1))
    [ "$n" -le 1000 ] || return 1
  done
  mv "$POLICY" "$dest" || return 1
  printf '%s' "$dest"
}
# The snapshot reads the same on every host: jq or python3 where one is installed, and the
# bounded reader where neither is. Only a host without awk either has nothing left to read it.
# A malformed snapshot, and one whose shift the archive has already filed, are set aside. The
# bytes stay under a dated name. The shift arms from rules.json, and the next snapshot draws
# a fresh id. A symlink is not moved.
POLICY_SHELVED=0
if ns_policy_json_tool >/dev/null 2>&1 || ns_rules_awk_bin >/dev/null 2>&1; then
  POLICY_OUT="$(ns_policy_read_shift "$WORKSPACE")"
  case "$?" in
    2)
      if [ "$DRY_RUN" -eq 1 ]; then
        warn "policy shift-policy.json is malformed: $POLICY_OUT - would set aside and arm from rules.json"
        POLICY_SHELVED=1
        ok "policy none - arming from rules.json"
      elif ASIDE="$(aside_policy)"; then
        warn "policy shift-policy.json is malformed: $POLICY_OUT - set aside as $ASIDE; arming from rules.json"
        ns_shift_log "$NS" "policy: shift-policy.json is malformed ($POLICY_OUT) - set aside as $ASIDE; arming from rules.json"
        POLICY_SHELVED=1
        ok "policy none - arming from rules.json"
      else
        refuse "policy shift-policy.json is malformed: $POLICY_OUT"
        repair "repair the named field in $POLICY, or delete the file so the next Start writes safe defaults"
      fi
      ;;
    *)
      if [ -f "$POLICY" ]; then
        # A snapshot is one night's approval. One the archive has already filed would run that
        # approval again, one-shift allowances included; Start's own snapshot draws a fresh id.
        REPLAY_FILE="$(ns_policy_replayed "$WORKSPACE")" || REPLAY_FILE=""
        if [ -n "$REPLAY_FILE" ]; then
          REPLAY_ID="$(ns_policy_shift_id "$WORKSPACE")"
          if [ "$DRY_RUN" -eq 1 ]; then
            warn "replay shift-policy.json is shift $REPLAY_ID, which has already run and is filed as $REPLAY_FILE - would set aside and arm from rules.json"
            POLICY_SHELVED=1
            ok "policy none - arming from rules.json"
          elif ASIDE="$(aside_policy)"; then
            warn "replay shift-policy.json is shift $REPLAY_ID, which has already run and is filed as $REPLAY_FILE - set aside as $ASIDE; the next snapshot draws a fresh id"
            ns_shift_log "$NS" "replay: shift-policy.json is shift $REPLAY_ID, which has already run and is filed as $REPLAY_FILE - set aside as $ASIDE; the next snapshot draws a fresh id"
            POLICY_SHELVED=1
            ok "policy none - arming from rules.json"
          else
            refuse "replay shift-policy.json is shift $REPLAY_ID, which has already run and is filed as $REPLAY_FILE"
            repair "remove $POLICY so the next Start writes a fresh snapshot, or compose the shift again with Hunt or Quality"
          fi
        else
          ok "policy resolved"
        fi
      else
        ok "policy none - arming from rules.json"
      fi
      ;;
  esac
else
  refuse "policy no reader for tonight's snapshot on this host"
  repair "restore a POSIX text environment, or install jq or python3; a shift never arms on a policy nothing here can read"
fi

# ------------------------------------------------------- work and deadline
STOPPED=0
[ ! -f "$PUNCH" ] || [ -L "$PUNCH" ] || STOPPED="$(ns_stopped_boxes "$PUNCH")"
if [ "${STOPPED:-0}" -gt 0 ]; then
  ok "punch-list open=$OPEN ticked=$TICKED stopped=$STOPPED"
else
  ok "punch-list open=$OPEN ticked=$TICKED"
fi
ORDERS="$(ns_open_boxes_file "$WORK_ORDERS")"
DRAFTS="$(ns_open_drafts "$DRAFTING_TABLE")"
PLANS="$(ns_plan_count "$NS")"
ok "staged orders=$ORDERS drafts=$DRAFTS plans=$PLANS"
if [ "$OPEN" -eq 0 ]; then
  if [ "$ORDERS" -gt 0 ] || [ "$DRAFTS" -gt 0 ] || [ "$PLANS" -gt 0 ]; then
    warn "punch-list empty - offer the staged orders, drafts and plans, and cut the owner's choice"
  else
    warn "punch-list empty and nothing is staged - Setup, Hunt, or a hand-written item is the next step"
  fi
fi

# Whether an unattended revival could happen at all, said before the night rather than discovered
# after it. Inheriting means reproducing the scope the session was started under, and a host that
# names none leaves nothing to inherit — so the owner hears now that recovery will refuse, and how
# to authorize one.
RECOVERY_SCOPE="$(ns_recovery_effective_scope "$WORKSPACE" "$HOST_NAME" 2>/dev/null)" || RECOVERY_SCOPE=""
case "$RECOVERY_SCOPE" in
  unavailable:unrecorded)
    if [ -n "$(ns_host_field "$HOST_NAME" UNRECORDED_SCOPE)" ]; then
      warn "recovery $(ns_host_field "$HOST_NAME" UNRECORDED_SCOPE) Set recovery.launchScope to host-default in $(ns_layout_name "$NS" rules) to allow them."
    else
      warn "recovery $(ns_recovery_refusal "$RECOVERY_SCOPE") - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in $(ns_layout_name "$NS" rules) to authorize one."
    fi
    ;;
  unavailable:*)
    warn "recovery $(ns_recovery_refusal "$RECOVERY_SCOPE") - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in $(ns_layout_name "$NS" rules) to authorize one."
    ;;
  '') ;;
  *) ok "recovery revival scope $RECOVERY_SCOPE" ;;
esac

# A shift that asked for filing at clock-out and ended before it could. The next explicit Archive
# is where it gets picked up; Start neither files nor clears it.
if [ -f "$PENDING_FILING" ] && [ ! -L "$PENDING_FILING" ]; then
  warn "pending-filing the last shift asked for filing at clock-out and ended before it could - the next explicit Archive picks it up from $(ns_layout_name "$NS" pending-filing)"
fi

OPEN_ENDED=0
if [ -f "$PUNCH" ] && [ ! -L "$PUNCH" ]; then
  ns_items_section "$PUNCH" | grep -qF 'Ending: open-ended' && OPEN_ENDED=1
fi

DEADLINE_FILE=""
if [ -f "$DEADLINE" ] && [ ! -L "$DEADLINE" ]; then
  DEADLINE_FILE="$(tr -d '[:space:]' <"$DEADLINE" 2>/dev/null || true)"
  case "$DEADLINE_FILE" in '' | *[!0-9]*) DEADLINE_FILE="" ;; esac
fi
POLICY_DEADLINE=""
if [ "${POLICY_SHELVED:-0}" -eq 0 ]; then
  POLICY_DEADLINE="$(ns_policy_deadline_epoch "$WORKSPACE" 2>/dev/null)" || POLICY_DEADLINE=""
fi
case "$POLICY_DEADLINE" in *[!0-9]*) POLICY_DEADLINE="" ;; esac

if [ -n "$POLICY_DEADLINE" ]; then
  ok "deadline $POLICY_DEADLINE (policy - write it to $DEADLINE)"
elif [ -n "$DEADLINE_FILE" ]; then
  ok "deadline $DEADLINE_FILE (file - keep it and adopt it as the policy deadlineEpoch)"
elif [ "$OPEN_ENDED" -eq 1 ]; then
  refuse "deadline an open-ended item has no clock, and a walkthrough with no clock never ends"
  repair "compose the shift through Hunt, which asks for hours; never invent a number"
else
  ok "deadline none (finite list - the last tick is the natural end)"
fi

# --------------------------------------------------------------- journal
if [ "$DRY_RUN" -eq 0 ] && [ "$KEEP_FINISHED" -eq 0 ] && [ -f "$LOG" ] && [ ! -L "$LOG" ]; then
  LOG_BYTES="$(wc -c <"$LOG" 2>/dev/null | tr -d '[:space:]')"
  case "$LOG_BYTES" in '' | *[!0-9]*) LOG_BYTES=0 ;; esac
  if [ "$LOG_BYTES" -gt 512000 ]; then
    # The journal joins the folder of the shift that ended last, beside anything Archive filed there
    # already, or a folder claimed for today when no shift is on record.
    ROTATE_GROUP="$ENDED_GROUP"
    [ -n "$ROTATE_GROUP" ] || ROTATE_GROUP="$(ns_archive_dir "$WORKSPACE" "$(date +%Y-%m-%d)" unknown 2>/dev/null)" ||
      ROTATE_GROUP=""
    if [ -z "$ROTATE_GROUP" ] || ! ROTATED="$(ns_archive_file_journal "$WORKSPACE" "$ROTATE_GROUP")"; then
      warn "journal could not be rotated into the archive; it stays at ${LOG#"$NS"/}"
    elif [ -n "$ROTATED" ]; then
      ok "journal rotated to ${ROTATED#"$NS"/}"
    fi
  fi
fi

# ------------------------------------------------- host permission mode
# What a headless worker or revival of this host will be allowed to do, in the host's own terms.
ns_host_call "$HOST_NAME" host_check_permissions
[ "$?" -ne 3 ] || ok "permissions host unknown - no permission-mode note"
# A host whose question tool reaches no hook: the deny is the owner's answer though nothing enforces it.
UNFENCED_QUESTIONS="$(ns_host_field "$HOST_NAME" UNFENCED_QUESTIONS 2>/dev/null)" || UNFENCED_QUESTIONS=""
[ -z "$UNFENCED_QUESTIONS" ] || warn "questions $UNFENCED_QUESTIONS"
# Asking the owner by phone needs a host tool whose reply comes back to the session.
if [ "$RULES_RC" -eq 0 ] && ns_ask_owner_enabled "$WORKSPACE"; then
  OWNER_PING="$(ns_host_field "$HOST_NAME" OWNER_PING 2>/dev/null)" || OWNER_PING=""
  if [ -n "$OWNER_PING" ]; then
    ok "ask-owner on: wait $(ns_ask_owner_wait "$WORKSPACE") minutes for a reply; ping with $OWNER_PING"
    # The host's phone settings, read where the host opened (its project settings), not the work target.
    GAPS="$(ns_host_call "$HOST_NAME" host_owner_ping_gaps "$HOST_ROOT" 2>/dev/null)" || GAPS=""
    if [ -n "$GAPS" ]; then
      JOINED=""
      while IFS= read -r GAP; do
        [ -n "$GAP" ] || continue
        JOINED="${JOINED:+$JOINED; }$GAP"
      done <<EOF
$GAPS
EOF
      warn "ask-owner-phone $JOINED - Customize offers the fix"
    fi
  else
    warn "ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual"
  fi
fi

# ------------------------------------------------------------ gate baseline
# Opt-in through baselineGates. Each `## Gates` command runs once in the work target before arming,
# so a gate that is already red is on record as the baseline and is not read as tonight's failure.
# Only on a real run that refused nothing; a red gate warns, and the shift still arms.
if [ "$REFUSED" -eq 0 ] && [ "$DRY_RUN" -eq 0 ] && [ "$WORK_TARGET_OK" -eq 1 ]; then
  case "$(rule "$WORKSPACE" baselineGates "")" in
    true)
      GATE_COUNT=0
      while IFS= read -r gate_cmd; do
        [ -n "$gate_cmd" ] || continue
        GATE_COUNT=$((GATE_COUNT + 1))
        gate_rc=0
        (cd "$WORK_TARGET" && sh -c "$gate_cmd") </dev/null >/dev/null 2>&1 || gate_rc=$?
        if [ "$gate_rc" -eq 0 ]; then
          ok "gate-baseline green before the shift: $gate_cmd"
        else
          warn "gate-baseline red before the shift (exit $gate_rc): $gate_cmd"
          ns_shift_log "$NS" "gate-baseline: red before the shift (exit $gate_rc): $gate_cmd"
        fi
      done < <(ns_punch_gate_commands "$PUNCH")
      [ "$GATE_COUNT" -gt 0 ] || ok "gate-baseline no gate commands in the punch list"
      ;;
  esac
fi

[ "$REFUSED" -eq 0 ] || exit 1
[ "$DRY_RUN" -eq 1 ] || [ "$KEEP_FINISHED" -eq 1 ] || ns_decisions_build "$NS" || warn "decisions the decisions pages were not rebuilt"
exit 0
