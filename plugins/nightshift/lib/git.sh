#!/usr/bin/env bash
# Git inspection and commit-safety helpers shared by Nightshift hooks.

# repo_root <project-dir> [candidate-dir ...]
#
# Echo the top level of the git repository the hooks should inspect, or return 1 when that
# cannot be decided. The recommended layout opens Claude Code in a plain workspace folder that
# holds the repo one level down, so the project dir is frequently not a repository itself:
#
#   my-project/        <- project dir, not a repo
#   ├── repo/          <- what the guards must inspect
#   └── .nightshift/   <- run state, with its own receipts repo
#
# Candidates are tried in order — the tool's own working directory first, since a commit runs
# from inside the repo it lands in — then the project dir, then a single level below it.
# Children whose own name is hidden are skipped, which keeps .nightshift's receipts repo out of
# the search; a hidden component anywhere else in the path is none of our business.
# Two distinct repositories below the project dir are undecidable: callers that guard a commit
# must treat that as a denial rather than pick one.
repo_root() {
  local project="$1"
  shift
  local d top found="" child base

  for d in "$@" "$project"; do
    [ -n "$d" ] || continue
    top="$(git -C "$d" rev-parse --show-toplevel 2>/dev/null)" || continue
    printf '%s' "$top"
    return 0
  done

  for child in "$project"/*/; do
    base="${child%/}"
    base="${base##*/}"
    case "$base" in .*) continue ;; esac
    top="$(git -C "$child" rev-parse --show-toplevel 2>/dev/null)" || continue
    if [ -n "$found" ] && [ "$found" != "$top" ]; then
      return 1
    fi
    found="$top"
  done

  [ -n "$found" ] || return 1
  printf '%s' "$found"
}

# ns_claude_trusts_repo <dir> — status 0 when Claude Code has trusted the repository <dir> belongs to,
# 1 when it has not, 2 when that cannot be read (no jq, no config file). Claude Code keys trust by the
# repository's main checkout, so a linked worktree is trusted exactly when its repository is, and it
# ignores the permission grants in the project settings of a repository it has not trusted. The
# record is projects[<checkout>].hasTrustDialogAccepted in .claude.json, under CLAUDE_CONFIG_DIR when
# that is set and the home folder otherwise.
ns_claude_trusts_repo() {
  local repo cfg="${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json"
  command -v jq >/dev/null 2>&1 && [ -f "$cfg" ] || return 2
  repo="$(git -C "$1" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" || return 2
  repo="${repo%/.git}"
  jq -e --arg p "$repo" '.projects[$p].hasTrustDialogAccepted == true' "$cfg" >/dev/null 2>&1 || return 1
}

# ns_claude_repo_root <dir> — the main checkout of the repository <dir> belongs to.
ns_claude_repo_root() {
  local repo
  repo="$(git -C "$1" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" || return 1
  printf '%s' "${repo%/.git}"
}

# ns_json_string_list <compact-json-array> — each string of a JSON string array, one per line, as the
# rules reader prints an array. jq when installed; otherwise the reader's own quoting, which carries
# no commas or quotes inside an entry.
ns_json_string_list() {
  [ -n "$1" ] && [ "$1" != '[]' ] || return 0
  if command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -r '.[]? | strings' 2>/dev/null
    return 0
  fi
  printf '%s' "$1" | sed 's/^\[//; s/\]$//' | tr ',' '\n' | sed 's/^"//; s/"$//'
}

# ns_shift_worktree_field <workspace> <key> — one `key=value` line of the shift worktree record
# (path, branch, base, checkout, shift). Status 1 when the record or the key is absent.
ns_shift_worktree_field() {
  local f line
  ns_layout_set f "$1/.nightshift" shift-worktree
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  line="$(sed -n "s/^$2=//p" "$f" | head -n1 | tr -d '\r')"
  [ -n "$line" ] || return 1
  printf '%s' "$line"
}

# The shift id a continued shift's records carry from Start's preflight, which decides that the
# shift goes on, to the snapshot and worktree phases, which give it its new id.
NS_SHIFT_CONTINUED=continued

# ns_shift_carry <workspace> — a shift that goes on keeps the worktree and the file map it started:
# both records are marked continued, and the phase that knows the new shift id adopts them.
ns_shift_carry() {
  local ns="$1/.nightshift" f
  if ns_layout_set f "$ns" shift-worktree 2>/dev/null && [ -f "$f" ] && [ ! -L "$f" ] &&
    ns_shift_worktree_field "$1" path >/dev/null; then
    ns_record_set "$f" shift "$NS_SHIFT_CONTINUED" || return 1
  fi
  if ns_layout_set f "$ns" file-map 2>/dev/null && [ -n "$(ns_record_get "$f" base)" ]; then
    ns_record_set "$f" shift "$NS_SHIFT_CONTINUED" || return 1
  fi
  return 0
}

# ns_shift_worktree_current <workspace> — status 0 printing the worktree path when the record
# belongs to the shift on record now (its policy, its ending once clocked out, or a shift Start is
# continuing) and the directory is still a checkout. A record left by an earlier shift is never
# followed.
ns_shift_worktree_current() {
  local ws="$1" path shift_id current ended
  path="$(ns_shift_worktree_field "$ws" path)" || return 1
  shift_id="$(ns_shift_worktree_field "$ws" shift)" || return 1
  current="$(ns_policy_shift_id "$ws" 2>/dev/null)" || current=""
  ended="$(ns_ended_field "$ws" shiftId 2>/dev/null)" || ended=""
  [ "$shift_id" = "$current" ] || [ "$shift_id" = "$ended" ] || [ "$shift_id" = "$NS_SHIFT_CONTINUED" ] ||
    return 1
  [ -d "$path" ] && [ ! -L "$path" ] || return 1
  git -C "$path" rev-parse --show-toplevel >/dev/null 2>&1 || return 1
  printf '%s' "$path"
}

# ns_work_target <workspace>
#
# Resolve the work target Nightshift works on while keeping run state in <workspace>/.nightshift.
# A shift running in its own worktree works there: the worktree record of the shift on record wins.
# Otherwise this is the owner's checkout, ns_owner_work_target.
ns_work_target() {
  local mode path
  mode="$(ns_work_mode "$1")" || return 1
  if [ "$mode" != artifact ] && path="$(ns_shift_worktree_current "$1")"; then
    printf '%s' "$path"
    return 0
  fi
  ns_owner_work_target "$1"
}

# ns_git_user_name <workspace> — the Git user name of the work target.
# The work target is where the shift commits. When that target cannot be resolved, the name is
# read from the workspace. Empty when Git has no user name.
ns_git_user_name() {
  local ws="${1-}" target="" name=""
  [ -n "$ws" ] || return 0
  target="$(ns_work_target "$ws" 2>/dev/null)" || target="$ws"
  name="$(git -C "$target" config user.name 2>/dev/null)" || name=""
  printf '%s' "$name" | tr -d '\r\n'
}

# ns_owner_work_target <workspace>
#
# The owner's own work target, never a shift worktree. Setup persists the choice in
# .nightshift/run/work-target and the mode in .nightshift/run/work-mode. Readers prefer those
# records so resumed, scheduled, and revived sessions do not rediscover a different folder. The
# path record may be absolute or relative to the workspace.
# Return 2 when several child repositories make an unstored repository choice ambiguous, 3 when
# the target is a disposable scratch path, 1 when nothing can be resolved.
ns_owner_work_target() {
  local project="$1" record target="" child base top found="" mode=""
  ns_layout_set record "$project/.nightshift" work-target
  mode="$(ns_work_mode "$project")" || return 1
  if [ -L "$record" ]; then
    return 1
  fi
  if [ -s "$record" ]; then
    IFS= read -r target <"$record" || true
    target="${target%$'\r'}"
    target="$(ns_msys_path "$target")"
    case "$target" in /*) ;; *) target="$project/$target" ;; esac
    top="$(cd -P "$target" 2>/dev/null && pwd)" || return 1
    if ns_is_scratch_path "$top"; then
      return 3
    fi
    if [ "$mode" = artifact ]; then
      [ -d "$top" ] || return 1
      printf '%s' "$top"
      return 0
    fi
    # git.exe's -C rejects /c/Users/... even when bash can cd there. Run from inside.
    top="$(cd -P "$target" 2>/dev/null && git rev-parse --show-toplevel)" || return 1
    printf '%s' "$top"
    return 0
  fi
  if [ "$mode" = artifact ]; then
    top="$(cd -P "$project" 2>/dev/null && pwd)" || return 1
    if ns_is_scratch_path "$top"; then
      return 3
    fi
    printf '%s' "$top"
    return 0
  fi

  if top="$(git -C "$project" rev-parse --show-toplevel 2>/dev/null)"; then
    printf '%s' "$top"
    return 0
  fi

  for child in "$project"/*/; do
    base="${child%/}"; base="${base##*/}"
    case "$base" in .*) continue ;; esac
    [ -L "${child%/}" ] && continue
    top="$(git -C "$child" rev-parse --show-toplevel 2>/dev/null)" || continue
    if [ -n "$found" ] && [ "$found" != "$top" ]; then return 2; fi
    found="$top"
  done
  [ -n "$found" ] || return 1
  printf '%s' "$found"
}

# ns_record_work_target <workspace> <path> [repository|artifact]
# Persist an absolute canonical work-target path atomically. The optional mode defaults to
# repository and is written to .nightshift/run/work-mode. Artifact mode records a persistent
# directory and does not require Git. Scratch paths are refused.
ns_record_work_target() {
  local project="$1" target="$2" mode="${3:-repository}" top record tmp
  case "$mode" in repository | artifact) ;; *) return 1 ;; esac
  if ns_is_scratch_path "$target"; then
    return 3
  fi
  if [ "$mode" = artifact ]; then
    top="$(cd -P "$target" 2>/dev/null && pwd)" || return 1
    [ -d "$top" ] || return 1
  else
    top="$(git -C "$target" rev-parse --show-toplevel 2>/dev/null)" || return 1
  fi
  if ns_is_scratch_path "$top"; then
    return 3
  fi
  ns_state_dir_ensure "$project" || return 1
  ns_record_work_mode "$project" "$mode" || return 1
  ns_layout_set record "$project/.nightshift" work-target
  tmp="${record%/*}/.work-target.$$"
  printf '%s\n' "$top" >"$tmp" || return 1
  mv "$tmp" "$record"
  ns_ensure_work_target_link "$project" || return 1
}

# target_repo <command> <base-dir>
#
# A command can name the repository it acts on — `git -C <dir> commit`, or `cd <dir> && git
# commit` — and that repository, not the session's working directory, is where the commit
# lands. Resolve it so the guards inspect what is actually being written to.
#
#   0 + path  the command names a directory and it resolves to a repository
#   1         it names one that is NOT a repository — nothing can be verified about it
#   2         it names none; the caller should fall back to repo_root
target_repo() {
  local cmd="$1" base="$2" d=""

  d="$(printf '%s' "$cmd" |
    sed -n "s/.*git[[:space:]]\{1,\}-C[[:space:]]\{1,\}['\"]\{0,1\}\([^'\"[:space:];&|]\{1,\}\).*/\1/p" |
    head -n1)"
  if [ -z "$d" ]; then
    d="$(printf '%s' "$cmd" |
      sed -n "s/^[[:space:]]*cd[[:space:]]\{1,\}['\"]\{0,1\}\([^'\"[:space:];&|]\{1,\}\)['\"]\{0,1\}[[:space:]]*&&.*/\1/p" |
      head -n1)"
  fi
  [ -n "$d" ] || return 2

  case "$d" in /*) ;; *) d="$base/$d" ;; esac
  top="$(git -C "$d" rev-parse --show-toplevel 2>/dev/null)" || return 1
  printf '%s' "$top"
  return 0
}

# commit_stages_implicitly <command>
#
# True when a `git commit` will pick up changes the index does not hold yet: `-a`/`--all` (and
# clustered short forms such as `-am`), or an explicit pathspec after `--`. Those commits are
# not described by `git diff --cached`, so a guard reading only the index would inspect the
# wrong content.
commit_stages_implicitly() {
  printf '%s' "$1" | grep -qE '(^|[[:space:]])--all([[:space:]]|$)' && return 0
  printf '%s' "$1" | grep -qE '(^|[[:space:]])-[a-zA-Z]*a[a-zA-Z]*([[:space:]]|$)' && return 0
  printf '%s' "$1" | grep -qE '(^|[[:space:]])--([[:space:]]|$)' && return 0
  return 1
}

# ns_git_verb_tail <command> <add|commit>
# Print the words after that git verb. Return 1 when the verb is absent.
ns_git_verb_tail() {
  local cmd="$1" verb="$2" seen=0 word
  # shellcheck disable=SC2086
  set -- $cmd
  for word in "$@"; do
    if [ "$seen" -eq 1 ]; then
      printf '%s\n' "$word"
      continue
    fi
    [ "$word" = "$verb" ] && seen=1
  done
  [ "$seen" -eq 1 ]
}

# Replay add/commit against a copied index so guards can ask Git what would be written
# without mutating the working index. 0 = prepared ($NS_GIT_PROSP_DIR, GIT_INDEX_FILE),
# 1 = no-op / empty, 2 = cannot model this command (fail closed).
ns_git_prospective_prepare() { # <repo> <command> <add|commit>
  local repo="$1" cmd="$2" verb="$3" tmp src word rest=0 skip=0 form=index
  local -a paths=()
  NS_GIT_PROSP_DIR=""
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/ns-git.XXXXXX")" || return 2
  src="$(git -C "$repo" rev-parse --absolute-git-dir 2>/dev/null)" || { rm -rf "$tmp"; return 2; }
  src="$src/index"
  if [ -f "$src" ]; then
    cp "$src" "$tmp/index" || { rm -rf "$tmp"; return 2; }
  fi
  export GIT_INDEX_FILE="$tmp/index"
  NS_GIT_PROSP_DIR="$tmp"
  git -C "$repo" ls-files --stage -z >"$tmp/before" 2>/dev/null || :

  while IFS= read -r word; do
    [ -n "$word" ] || continue
    if [ "$skip" -eq 1 ]; then
      skip=0
      continue
    fi
    if [ "$rest" -eq 1 ]; then
      [ "$word" = MSG ] || paths+=("$word")
      continue
    fi
    case "$word" in
      --) rest=1 ;;
      --all | -A)
        if [ "$verb" = add ]; then form=all
        else form=tracked
        fi
        ;;
      --update | -u) form=tracked ;;
      --include | -i) [ "$verb" = commit ] && form=include ;;
      --only | -o) [ "$verb" = commit ] && form=only ;;
      -m | --message | --file | --author | --date | --cleanup)
        skip=1
        ;;
      --message=* | --file=* | --author=* | --date=* | MSG) ;;
      --allow-empty | --allow-empty-message | --no-verify | --no-edit | --quiet | --signoff | -q | -s | -n | --no-gpg-sign | --porcelain | --verbose | -v | --force | -f | --ignore-missing | --refresh)
        ;;
      --amend | --patch | -p | --interactive | --chmod=* | --edit | -e | --fixup | --squash | --reuse-message | --reedit-message)
        ns_git_prospective_cleanup
        return 2
        ;;
      -*)
        if [ "$verb" = commit ] && printf '%s' "$word" | grep -qE '^-[[:alpha:]]*a[[:alpha:]]*$'; then
          form=tracked
        elif [ "$verb" = commit ] && printf '%s' "$word" | grep -qE '^-[[:alpha:]]*i[[:alpha:]]*$'; then
          form=include
        elif [ "$verb" = commit ] && printf '%s' "$word" | grep -qE '^-[[:alpha:]]*o[[:alpha:]]*$'; then
          form=only
        elif [ "$verb" = add ] && printf '%s' "$word" | grep -qE '^-[[:alpha:]]*A[[:alpha:]]*$'; then
          form=all
        elif [ "$verb" = add ] && printf '%s' "$word" | grep -qE '^-[[:alpha:]]*u[[:alpha:]]*$'; then
          form=tracked
        else
          ns_git_prospective_cleanup
          return 2
        fi
        ;;
      *) [ "$word" = MSG ] || paths+=("$word") ;;
    esac
  done < <(ns_git_verb_tail "$cmd" "$verb")

  if [ "$verb" = commit ] && [ "${#paths[@]}" -gt 0 ] && [ "$form" = index ]; then
    form=only
  fi

  case "$verb-$form" in
    add-index)
      if [ "${#paths[@]}" -eq 0 ]; then
        :
      else
        git -C "$repo" add -- "${paths[@]}" >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; }
      fi
      ;;
    add-all) git -C "$repo" add -A >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; } ;;
    add-tracked) git -C "$repo" add -u >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; } ;;
    commit-index) ;;
    commit-tracked) git -C "$repo" add -u >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; } ;;
    commit-include)
      if [ "${#paths[@]}" -gt 0 ]; then
        git -C "$repo" add -- "${paths[@]}" >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; }
      fi
      ;;
    commit-only)
      git -C "$repo" read-tree HEAD >/dev/null 2>&1 || git -C "$repo" read-tree --empty >/dev/null 2>&1 || {
        ns_git_prospective_cleanup
        return 2
      }
      if [ "${#paths[@]}" -gt 0 ]; then
        git -C "$repo" add -- "${paths[@]}" >/dev/null 2>&1 || { ns_git_prospective_cleanup; return 2; }
      fi
      ;;
    *) ns_git_prospective_cleanup; return 2 ;;
  esac
  return 0
}

ns_git_prospective_cleanup() {
  [ -n "${NS_GIT_PROSP_DIR:-}" ] && rm -rf "$NS_GIT_PROSP_DIR"
  unset GIT_INDEX_FILE NS_GIT_PROSP_DIR
}

# Print NUL-delimited paths this add/commit would write. 2 = cannot model.
ns_git_prospective_paths() { # <repo> <command> <add|commit>
  local repo="$1" cmd="$2" verb="$3" rc line _path
  ns_git_prospective_prepare "$repo" "$cmd" "$verb"
  rc=$?
  [ "$rc" -eq 0 ] || return "$rc"
  if [ "$verb" = add ]; then
    tr '\0' '\n' <"$NS_GIT_PROSP_DIR/before" >"$NS_GIT_PROSP_DIR/before.nl" 2>/dev/null || :
    git -C "$repo" ls-files --stage -z 2>/dev/null | tr '\0' '\n' >"$NS_GIT_PROSP_DIR/after.nl" || :
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      grep -F -x -- "$line" "$NS_GIT_PROSP_DIR/before.nl" >/dev/null 2>&1 && continue
      printf '%s\0' "${line#*	}"
    done <"$NS_GIT_PROSP_DIR/after.nl"
    # A deletion has no after-index entry, so the loop above never emits it.
    sed 's/^[^	]*	//' "$NS_GIT_PROSP_DIR/after.nl" | sort -u >"$NS_GIT_PROSP_DIR/after.paths"
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      _path="${line#*	}"
      grep -F -x -- "$_path" "$NS_GIT_PROSP_DIR/after.paths" >/dev/null 2>&1 && continue
      printf '%s\0' "$_path"
    done <"$NS_GIT_PROSP_DIR/before.nl"
  else
    git -C "$repo" diff --cached --name-only -z --no-ext-diff HEAD 2>/dev/null \
      || git -C "$repo" diff --cached --name-only -z --no-ext-diff 2>/dev/null \
      || true
  fi
  ns_git_prospective_cleanup
  return 0
}

# Print the diff this commit would write. 2 = cannot model.
ns_git_prospective_diff() { # <repo> <command>
  local repo="$1" cmd="$2" rc
  ns_git_prospective_prepare "$repo" "$cmd" commit
  rc=$?
  [ "$rc" -eq 0 ] || return "$rc"
  git -C "$repo" diff --cached --no-ext-diff HEAD 2>/dev/null \
    || git -C "$repo" diff --cached --no-ext-diff 2>/dev/null \
    || true
  ns_git_prospective_cleanup
  return 0
}
