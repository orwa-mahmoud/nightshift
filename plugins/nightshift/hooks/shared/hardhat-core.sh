#!/usr/bin/env bash
# Shared hardhat decisions. Host wrappers own payload parsing and deny response emission.

# The programs this file runs sit beside lib.sh.
_ns_hardhat_core_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_hardhat_core_dir" != "${BASH_SOURCE[0]}" ] || _ns_hardhat_core_dir=.
_ns_hardhat_core_lib="$_ns_hardhat_core_dir/../../lib"
_ns_hardhat_scan_awk="$_ns_hardhat_core_dir/hardhat-scan.awk"

# Armed site rules apply until clock-out writes ENDED. STOP is a stop-work order, not
# the ending — open boxes stay as the record and do not stand the hardhat down. Reset
# is the manual escape. A punch list that exists but will not count keeps the site armed:
# only a readable list with every box ticked takes the hardhat off.
ns_hardhat_active() {
  local run
  # A conversation that belongs to none of several runs is still on a site where shifts run: it
  # stays under the shared rules and the control-file guard while any run is active.
  if [ -n "${NS:-}" ] && ns_layout_per_run "$NS" punch-list && ! ns_layout_run_set run "$NS"; then
    while IFS= read -r run; do
      [ -n "$run" ] || continue
      NIGHTSHIFT_RUN="$run" _ns_hardhat_run_active && return 0
    done <<RUNS
$(ns_layout_runs "$NS")
RUNS
    return 1
  fi
  _ns_hardhat_run_active
}

# _ns_hardhat_run_active — the run the caller resolves is armed, not ended, and has open boxes or a
# stop-work order still standing.
_ns_hardhat_run_active() {
  local _open _armed _stop _ended _punch
  ns_layout_set _ended "$NS" ended
  ns_layout_set _punch "$NS" punch-list
  if [ -f "$_ended" ] && [ ! -L "$_ended" ]; then
    return 1
  fi
  ns_layout_set _armed "$NS" armed
  ns_layout_set _stop "$NS" stop
  [ -f "$_armed" ] || return 1
  [ -f "$_punch" ] || return 1
  if [ -f "$_stop" ] && [ ! -L "$_stop" ]; then
    return 0
  fi
  _open="$(ns_open_boxes "$_punch")" || return 0
  [ "$_open" -gt 0 ]
}

# ns_hardhat_state_name <key> — a state file as a message names it, `.nightshift/<path>` in this
# workspace's layout.
ns_hardhat_state_name() {
  ns_layout_name "${NS:-}" "$1"
}

ns_hardhat_is_command_tool() {
  ns_list_has "$1" "${NS_HOST_SHELL_TOOLS:-}"
}

# The answer an armed shift gives a call whose hook payload is not a JSON object: no guard can see
# what the call would do. hooks/windows/hardhat.ps1 carries the same two sentences for native Windows.
NS_HARDHAT_UNREADABLE_DENY='BLOCKED: the hook payload is unreadable while a shift is active. Retry after the host can provide valid hook JSON.'
NS_HARDHAT_UNREADABLE_LOG='hardhat: the host sent a hook payload that is not a JSON object, and the call was refused'

# ns_hardhat_payload_unreadable <raw-payload> — status 0 when the payload is empty or is not a
# JSON object. An empty payload is unreadable with or without jq: no guard can see the call.
# A non-empty payload without jq is read field by field as before. Cursor's fallbacks run before
# this check, so only a payload that is still empty after them is refused.
ns_hardhat_payload_unreadable() {
  [ -n "$1" ] || return 0
  command -v jq >/dev/null 2>&1 || return 1
  ! printf '%s' "$1" | jq -e 'type == "object"' >/dev/null 2>&1
}

# ns_hardhat_refuse_unreadable <nightshift-dir> — record the refusal once in this shift's log, so the
# owner sees it in the morning, and print the deny reason.
ns_hardhat_refuse_unreadable() {
  local log
  ns_layout_set log "$1" shift-log
  grep -qF -- "$NS_HARDHAT_UNREADABLE_LOG" "$log" 2>/dev/null || ns_shift_log "$1" "$NS_HARDHAT_UNREADABLE_LOG"
  printf '%s' "$NS_HARDHAT_UNREADABLE_DENY"
}

ns_hardhat_binding_probe() { # $1 = canonical tool name, $2 = command
  ns_hardhat_is_command_tool "$1" || return 1
  [ "$2" = ": nightshift-binding-probe" ] || [ "$2" = "\$null = 'nightshift-binding-probe'" ]
}

# A sed operand is the program, not a file, when it looks like an expression.
_ns_hardhat_sed_program() {
  case "$1" in
    s?* | y?* | [0-9]* | /* | '{'* | '}' | d | p | q | n | a?* | c?*) return 0 ;;
  esac
  return 1
}

# Print path-shaped pieces of an interpreter script. A word with no slash is prose.
_ns_hardhat_emit_named_paths() {
  local s="$1" tok
  s="$(printf '%s' "$s" | tr '\"'\''`()[]{},;' '            ')"
  # shellcheck disable=SC2086 # path pieces were split on purpose
  for tok in $s; do
    case "$tok" in
      */* | *\\*) printf '%s\n' "$tok" ;;
    esac
  done
}

# _ns_hardhat_emit_command_targets <depth> <word>... — paths one simple command writes.
_ns_hardhat_emit_command_targets() {
  local depth="$1" i=0 n base w mode="" inplace=0 skip=0 take=0 seen=0
  local -a arg
  shift
  arg=("$@")
  n=${#arg[@]}
  [ "$n" -gt 0 ] || return 0
  while [ "$i" -lt "$n" ]; do
    case "${arg[$i]}" in
      [A-Za-z_][A-Za-z0-9_]*=*) i=$((i + 1)) ;;
      *) break ;;
    esac
  done
  [ "$i" -lt "$n" ] || return 0
  base="${arg[$i]##*/}"
  i=$((i + 1))
  if [ "$i" -eq "$n" ]; then
    case "$base" in
      rm | rmdir | unlink | mv | cp | tee | touch | truncate | ln | sed \
        | Remove-Item | Move-Item | Rename-Item | Copy-Item | Set-Content | Add-Content | Out-File \
        | New-Item | Clear-Content | del | erase | bash | sh | dash | zsh | ksh | ash | eval \
        | python | python3 | node | ruby | perl | php | pwsh | powershell)
        return 0
        ;;
    esac
    printf '%s\n' "${arg[$((i - 1))]}"
    return 0
  fi
  case "$base" in
    rm | rmdir | unlink | mv | cp | tee | touch | truncate | ln \
      | Remove-Item | Move-Item | Rename-Item | Copy-Item | New-Item | Clear-Content | del | erase)
      mode="paths"
      ;;
    Set-Content | Add-Content | Out-File) mode="content" ;;
    sed) mode="sed" ;;
    bash | sh | dash | zsh | ksh | ash | eval | pwsh | powershell) mode="shell" ;;
    python | python3 | node | ruby | perl | php) mode="other" ;;
    *) return 0 ;;
  esac
  while [ "$i" -lt "$n" ]; do
    w="${arg[$i]}"
    i=$((i + 1))
    if [ "$skip" -eq 1 ]; then
      skip=0
      continue
    fi
    if [ "$take" -eq 1 ]; then
      take=0
      case "$mode" in
        shell) _ns_hardhat_write_targets "$w" $((depth + 1)) ;;
        other) _ns_hardhat_emit_named_paths "$w" ;;
        *) printf '%s\n' "$w" ;;
      esac
      continue
    fi
    case "$mode" in
      paths)
        case "$w" in
          --) continue ;;
          --target-directory=*) printf '%s\n' "${w#*=}" ;;
          --target-directory | -t)
            case "$base" in
              cp | mv | ln) take=1 ;;
              touch) skip=1 ;;
            esac
            ;;
          -d | --date | -r | --reference | --time | -s | --size | -S | --suffix)
            case "$base" in
              cp | mv | ln)
                case "$w" in
                  -S | --suffix) skip=1 ;;
                esac
                ;;
              *) skip=1 ;;
            esac
            ;;
          -*) ;;
          *) printf '%s\n' "$w" ;;
        esac
        ;;
      content)
        case "$w" in
          -Value | --Value | -InputObject | --InputObject) skip=1 ;;
          -Path | --Path | -LiteralPath | --LiteralPath | -FilePath | --FilePath) take=1 ;;
          -*) ;;
          *)
            if [ "$seen" -eq 0 ]; then
              printf '%s\n' "$w"
              seen=1
            fi
            ;;
        esac
        ;;
      sed)
        case "$w" in
          -e | -f | --expression | --file) skip=1 ;;
          -i | --in-place | -i.* | --in-place=*) inplace=1 ;;
          -*) ;;
          *)
            if [ "$inplace" -eq 1 ] && ! _ns_hardhat_sed_program "$w"; then
              printf '%s\n' "$w"
            fi
            ;;
        esac
        ;;
      shell)
        case "$w" in
          -c | -e | --command | -Command | --eval | -[a-zA-Z]*c*) take=1 ;;
          -*) ;;
          *)
            if [ "$base" = eval ]; then
              _ns_hardhat_write_targets "$w" $((depth + 1))
            else
              printf '%s\n' "$w"
            fi
            ;;
        esac
        ;;
      other)
        case "$w" in
          -c | -e | --command | -Command | --eval) take=1 ;;
          -*) ;;
          *) printf '%s\n' "$w" ;;
        esac
        ;;
    esac
  done
}

# Commit the word under construction. redir 1 prints it as an output target, 2 drops it.
_ns_hardhat_commit_word() {
  [ -n "$_ns_hh_tok" ] || return 0
  if [ "$_ns_hh_redir" -eq 1 ]; then
    printf '%s\n' "$_ns_hh_tok"
  elif [ "$_ns_hh_redir" -ne 2 ]; then
    _ns_hh_words+=("$_ns_hh_tok")
  fi
  _ns_hh_tok=""
  _ns_hh_redir=0
}

_ns_hardhat_fd_word() {
  case "$1" in
    '' | *[!0-9]*) return 1 ;;
  esac
  return 0
}

# Feed <text> to the linear scan. Status 2 when every marker byte occurs in the text, so the
# caller keeps the character scan. The scan prints a status line and then its result.
_ns_hardhat_scan_feed() {
  local text="$1" mode="$2" sep
  sep=$(printf '\034')
  case "$text" in *"$sep"*) sep=$(printf '\035') ;; esac
  case "$text" in *"$sep"*) sep=$(printf '\036') ;; esac
  case "$text" in *"$sep"*) sep=$(printf '\037') ;; esac
  case "$text" in *"$sep"*) return 2 ;; esac
  printf '%s%s' "$text" "$sep" | LC_ALL=C awk -v mode="$mode" -v RS="$sep" -f "$_ns_hardhat_scan_awk"
}

_ns_hardhat_apply_write_events() {
  local depth="$1" tag
  _ns_hh_words=()
  while IFS= read -r -d '' tag; do
    case "$tag" in
      X)
        _ns_hardhat_emit_command_targets "$depth" ${_ns_hh_words[@]+"${_ns_hh_words[@]}"}
        _ns_hh_words=()
        ;;
      W | R | S | B)
        IFS= read -r -d '' _ns_hh_span || return 1
        case "$tag" in
          W) _ns_hh_words+=("$_ns_hh_span") ;;
          R) printf '%s\n' "$_ns_hh_span" ;;
          S | B) _ns_hardhat_write_targets "$_ns_hh_span" $((depth + 1)) ;;
        esac
        ;;
      *) return 1 ;;
    esac
  done
}

# Status 0 when the linear scan produced the write targets. Status 1 when it did not run.
_ns_hardhat_scan_writes() {
  local text="$1" depth="$2" status
  {
    IFS= read -r -d '' status || status=ERR
    if [ "$status" != OK ]; then
      return 1
    fi
    _ns_hardhat_apply_write_events "$depth"
  } < <(_ns_hardhat_scan_feed "$text" writes)
}

# True when the command can name a write target, so the scanner has to walk it. A plain
# command of ordinary words cannot: the only target it could have is itself, and only when
# it is a single word that is not a writing verb.
# shellcheck disable=SC2016 # the two characters are a marker, not a substitution
_ns_hardhat_command_needs_write_scan() {
  case "$1" in
    '*** Add File: '* | '*** Update File: '* | '*** Delete File: '* | '*** Move to: '*) return 0 ;;
    *'>'* | *'<'* | *'$('* | *'`'* | *"'"* | *'"'* | *'|'* | *';'* | *'&'* | *'('* | *')'* | *'{'* | *'}'*)
      return 0
      ;;
  esac
  printf '%s' "$1" | LC_ALL=C grep -qE \
    '(^|[^[:alnum:]_])(rmdir|unlink|truncate|Remove-Item|Move-Item|Rename-Item|Copy-Item|Set-Content|Add-Content|Out-File|New-Item|Clear-Content|python3|powershell|touch|erase|bash|dash|eval|node|ruby|perl|php|pwsh|tee|sed|ash|zsh|ksh|del|rm|mv|cp|ln|sh)([[:space:]]|$)'
}

# _ns_hardhat_write_targets <command> <depth> — print write targets. Heredoc bodies are already
# data. A substitution and a shell -c script are commands of their own. Depth stops a loop.
_ns_hardhat_write_targets() {
  local input="$1" depth="$2" reduced="" i=0 n=0 c=""
  local -a saved_words=()
  local saved_tok="" saved_redir=0 saved_quote=""
  [ "$depth" -lt 4 ] || {
    _ns_hardhat_emit_named_paths "$input"
    return 0
  }
  [ -n "$input" ] || return 0
  case "$input" in
    '*** Add File: '* | '*** Update File: '* | '*** Delete File: '* | '*** Move to: '*)
      printf '%s\n' "${input#*: }"
      return 0
      ;;
  esac
  reduced="$(ns_hardhat_reduce_data_heredocs "$input")"
  saved_words=("${_ns_hh_words[@]+"${_ns_hh_words[@]}"}")
  saved_tok="${_ns_hh_tok:-}"
  saved_redir="${_ns_hh_redir:-0}"
  saved_quote="${_ns_hh_quote:-}"
  _ns_hh_words=()
  _ns_hh_tok=""
  _ns_hh_redir=0
  _ns_hh_quote=""
  n=${#reduced}
  if _ns_hardhat_scan_writes "$reduced" "$depth"; then
    _ns_hh_words=("${saved_words[@]+"${saved_words[@]}"}")
    _ns_hh_tok="$saved_tok"
    _ns_hh_redir="$saved_redir"
    _ns_hh_quote="$saved_quote"
    return 0
  fi
  while [ "$i" -lt "$n" ]; do
    c="${reduced:$i:1}"
    if [ -n "${_ns_hh_quote:-}" ]; then
      if [ "$c" = "$_ns_hh_quote" ]; then
        _ns_hh_quote=""
        i=$((i + 1))
        continue
      fi
      if [ "$_ns_hh_quote" = '"' ] && [ "$c" = $'\\' ]; then
        i=$((i + 1))
        [ "$i" -lt "$n" ] || break
        _ns_hh_tok="${_ns_hh_tok}${reduced:$i:1}"
        i=$((i + 1))
        continue
      fi
      if [ "$_ns_hh_quote" = '"' ] && [ "$c" = '$' ] && [ "${reduced:$((i + 1)):1}" = '(' ]; then
        i=$((i + 2))
        _ns_hardhat_take_substitution "$reduced" "$i" "$depth" || true
        i="${_ns_hh_scan_at:-$i}"
        continue
      fi
      if [ "$_ns_hh_quote" = '"' ] && [ "$c" = '`' ]; then
        i=$((i + 1))
        _ns_hardhat_take_backtick "$reduced" "$i" "$depth" || true
        i="${_ns_hh_scan_at:-$i}"
        continue
      fi
      _ns_hh_tok="${_ns_hh_tok}${c}"
      i=$((i + 1))
      continue
    fi
    case "$c" in
      "'")
        _ns_hh_quote="'"
        i=$((i + 1))
        continue
        ;;
      '"')
        _ns_hh_quote='"'
        i=$((i + 1))
        continue
        ;;
      ' ' | $'\t')
        _ns_hardhat_commit_word
        i=$((i + 1))
        continue
        ;;
      $'\n' | $'\r')
        _ns_hardhat_commit_word
        _ns_hardhat_emit_command_targets "$depth" ${_ns_hh_words[@]+"${_ns_hh_words[@]}"}
        _ns_hh_words=()
        i=$((i + 1))
        if [ "$c" = $'\r' ] && [ "${reduced:$i:1}" = $'\n' ]; then
          i=$((i + 1))
        fi
        continue
        ;;
      \\)
        if [ "${reduced:$((i + 1)):1}" = $'\n' ]; then
          i=$((i + 2))
          continue
        fi
        _ns_hh_tok="${_ns_hh_tok}${c}"
        i=$((i + 1))
        continue
        ;;
      '#')
        if [ -z "$_ns_hh_tok" ]; then
          while [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" != $'\n' ]; do
            i=$((i + 1))
          done
          continue
        fi
        ;;
      '$')
        if [ "${reduced:$((i + 1)):1}" = '(' ]; then
          _ns_hardhat_commit_word
          i=$((i + 2))
          _ns_hardhat_take_substitution "$reduced" "$i" "$depth" || true
          i="${_ns_hh_scan_at:-$i}"
          continue
        fi
        ;;
      '`')
        _ns_hardhat_commit_word
        i=$((i + 1))
        _ns_hardhat_take_backtick "$reduced" "$i" "$depth" || true
        i="${_ns_hh_scan_at:-$i}"
        continue
        ;;
      '>')
        if _ns_hardhat_fd_word "$_ns_hh_tok"; then
          _ns_hh_tok=""
        else
          _ns_hardhat_commit_word
        fi
        i=$((i + 1))
        if [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" = '>' ]; then
          i=$((i + 1))
        fi
        if [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" = '|' ]; then
          i=$((i + 1))
        fi
        _ns_hh_redir=1
        continue
        ;;
      '<')
        if _ns_hardhat_fd_word "$_ns_hh_tok"; then
          _ns_hh_tok=""
        else
          _ns_hardhat_commit_word
        fi
        i=$((i + 1))
        if [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" = '<' ]; then
          i=$((i + 1))
          if [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" = '-' ]; then
            i=$((i + 1))
          fi
        fi
        _ns_hh_redir=2
        continue
        ;;
      '&')
        next="${reduced:$((i + 1)):1}"
        if [ "$next" = '>' ]; then
          _ns_hardhat_commit_word
          i=$((i + 2))
          if [ "$i" -lt "$n" ] && [ "${reduced:$i:1}" = '>' ]; then
            i=$((i + 1))
          fi
          _ns_hh_redir=1
          continue
        fi
        _ns_hardhat_commit_word
        _ns_hardhat_emit_command_targets "$depth" ${_ns_hh_words[@]+"${_ns_hh_words[@]}"}
        _ns_hh_words=()
        if [ "$next" = '&' ]; then
          i=$((i + 2))
        else
          i=$((i + 1))
        fi
        continue
        ;;
      '|' | ';' | '(' | ')')
        _ns_hardhat_commit_word
        _ns_hardhat_emit_command_targets "$depth" ${_ns_hh_words[@]+"${_ns_hh_words[@]}"}
        _ns_hh_words=()
        if [ "$c" = '|' ] && [ "${reduced:$((i + 1)):1}" = '|' ]; then
          i=$((i + 2))
        elif [ "$c" = '|' ] && [ "${reduced:$((i + 1)):1}" = '&' ]; then
          i=$((i + 2))
        else
          i=$((i + 1))
        fi
        continue
        ;;
      '{' | '}')
        _ns_hardhat_commit_word
        i=$((i + 1))
        continue
        ;;
    esac
    _ns_hh_tok="${_ns_hh_tok}${c}"
    i=$((i + 1))
  done
  _ns_hardhat_commit_word
  _ns_hardhat_emit_command_targets "$depth" ${_ns_hh_words[@]+"${_ns_hh_words[@]}"}
  _ns_hh_words=("${saved_words[@]+"${saved_words[@]}"}")
  _ns_hh_tok="$saved_tok"
  _ns_hh_redir="$saved_redir"
  _ns_hh_quote="$saved_quote"
}

# From index <at>, read a $(...) body whose opening was already consumed. Recurse into it.
_ns_hardhat_take_substitution() {
  local s="$1" i="$2" depth="$3" nest=1 inner="" c="" q=""
  local n=${#s}
  while [ "$i" -lt "$n" ] && [ "$nest" -gt 0 ]; do
    c="${s:$i:1}"
    if [ -n "$q" ]; then
      inner="${inner}${c}"
      if [ "$c" = $'\\' ] && [ "$q" = '"' ]; then
        i=$((i + 1))
        [ "$i" -lt "$n" ] || break
        inner="${inner}${s:$i:1}"
      elif [ "$c" = "$q" ]; then
        q=""
      fi
      i=$((i + 1))
      continue
    fi
    case "$c" in
      "'" | '"')
        q="$c"
        inner="${inner}${c}"
        ;;
      '(')
        nest=$((nest + 1))
        inner="${inner}${c}"
        ;;
      ')')
        nest=$((nest - 1))
        if [ "$nest" -gt 0 ]; then
          inner="${inner}${c}"
        fi
        ;;
      *) inner="${inner}${c}" ;;
    esac
    i=$((i + 1))
  done
  [ -n "$inner" ] || {
    _ns_hh_scan_at=$i
    return 0
  }
  _ns_hardhat_write_targets "$inner" $((depth + 1))
  _ns_hh_scan_at=$i
}

_ns_hardhat_take_backtick() {
  local s="$1" i="$2" depth="$3" inner="" c="" n
  n=${#s}
  while [ "$i" -lt "$n" ]; do
    c="${s:$i:1}"
    i=$((i + 1))
    [ "$c" = '`' ] && break
    inner="${inner}${c}"
  done
  [ -n "$inner" ] || {
    _ns_hh_scan_at=$i
    return 0
  }
  _ns_hardhat_write_targets "$inner" $((depth + 1))
  _ns_hh_scan_at=$i
}

# ns_hardhat_command_write_targets <command> — one path per line this command writes, deletes,
# moves or replaces. Redirection targets, and the paths given to rm, rmdir, unlink, mv, cp, tee,
# touch, truncate, ln and sed -i. Quoted text stays one word, so a note that says "deadline" is
# not a path. Heredoc bodies are skipped the way ns_hardhat_reduce_data_heredocs already skips
# them. A file tool passes a bare path, and that path is the target.
ns_hardhat_command_write_targets() {
  _ns_hh_words=()
  _ns_hh_tok=""
  _ns_hh_redir=0
  _ns_hh_quote=""
  _ns_hh_scan_at=0
  if _ns_hardhat_command_needs_write_scan "$1"; then
    _ns_hardhat_write_targets "$1" 0
    return 0
  fi
  case "$1" in
    *[[:space:]]*) return 0 ;;
  esac
  [ -n "$1" ] || return 0
  printf '%s\n' "$1"
}

# True when this write target is the rules file. A variable counts by the file name.
ns_hardhat_rules_write_hit() {
  local target="$1" full="$2" normalized leaf
  normalized="$(printf '%s' "$target" | sed 's#\\#/#g; s#["'\'']##g')"
  [ -n "$normalized" ] || return 1
  case "$normalized" in
    *'$'* | *'`'*)
      leaf="${normalized##*/}"
      leaf="${leaf#./}"
      case "$leaf" in
        rules.json | nightshift-rules.json) return 0 ;;
      esac
      return 1
      ;;
  esac
  printf '%s' "$normalized" | grep -qE '(^|/)\.?nightshift/rules\.json$|(^|/)nightshift-rules\.json$' && return 0
  printf '%s' "$normalized" | grep -qE '\.nightshift/rules\.json|nightshift-rules\.json' && return 0
  if ns_hardhat_nightshift_dir_context "$full" || ns_hardhat_nightshift_dir_context "$normalized"; then
    leaf="${normalized##*/}"
    case "$leaf" in
      rules.json | nightshift-rules.json) return 0 ;;
    esac
  fi
  ns_hardhat_write_target_reaches_rules "$normalized"
}

ns_hardhat_rules_targeted() {
  local target
  while IFS= read -r target; do
    [ -n "$target" ] || continue
    ns_hardhat_rules_write_hit "$target" "$1" && return 0
  done <<EOF
$(ns_hardhat_command_write_targets "$1")
EOF
  return 1
}

# True when the command is already inside .nightshift — by path, by cd/pushd, or by payload cwd.
ns_hardhat_nightshift_dir_context() {
  local normalized="$1" cwd_norm ns_norm
  # `.nightshift && unlink .shift-armed` has no slash after the directory name.
  if printf '%s' "$normalized" | grep -qE '\.nightshift([/[:space:];&]|$)'; then
    return 0
  fi
  if printf '%s' "$normalized" |
      grep -qE '(^|[;&|()[:space:]])(cd|pushd)[[:space:]]+([^;&|()[:space:]]*/)?\.nightshift/?([;&|()[:space:]]|$)'; then
    return 0
  fi
  if [ -n "${CWD:-}" ] && [ -n "${NS:-}" ]; then
    cwd_norm="${CWD%/}"
    ns_norm="${NS%/}"
    case "$cwd_norm" in
      "$ns_norm" | "$ns_norm"/*) return 0 ;;
    esac
  fi
  return 1
}

ns_hardhat_lease_mentioned() {
  local normalized nightshift_context=0 run_rel
  normalized="$(printf '%s' "$1" | sed "s#\\\\/#/#g; s#[\"']##g")"
  if printf '%s' "$normalized" |
      grep -qE '(^|/)(\.shift-lease|\.mutex-scope)($|[^[:alnum:]_-])|(^|/)\.lease-lock\.d($|/)'; then
    return 0
  fi
  if ns_hardhat_nightshift_dir_context "$normalized"; then
    nightshift_context=1
  fi
  if [ "$nightshift_context" -eq 1 ]; then
    case "$normalized" in
      *'.shift-*'* | *'.shift-?'* | *'.shift-['* | *'.shift-{'* | *'.shift-$'* | *'.shift-`'* \
        | *'.lease-*'* | *'.lease-?'* | *'.lease-['* | *'.lease-{'* | *'.lease-$'* | *'.lease-`'* \
        | *'.mutex-*'* | *'.mutex-?'* | *'.mutex-['* | *'.mutex-{'* | *'.mutex-$'* | *'.mutex-`'* \
        | *'.nightshift/*'* | *'.nightshift/.*'* | *'.nightshift/.?'* \
        | *'{'*'shift-lease'* | *'{'*'lease-lock'* | *'{'*'mutex-scope'* ) return 0 ;;
    esac
    # A glob across the runtime directory reaches the lease as surely as one across the root.
    if ns_hardhat_control_dir_rel run_rel; then
      case "$normalized" in
        *"$run_rel/"'*'* | *"$run_rel/.*"* | *"$run_rel/.?"*) return 0 ;;
      esac
    fi
  fi
  # The delete verb must target .nightshift itself. `cd .nightshift && unlink .shift-armed`
  # is a control-file write, not `rm .nightshift`.
  if printf '%s' "$normalized" |
      grep -qE '(^|[;&|()[:space:]])(rm|rmdir|unlink|mv)[[:space:]]+([^;&|\n]*[[:space:]]+)?(\./)?\.nightshift/?([;&|()[:space:]]|$)'; then
    return 0
  fi
  if printf '%s' "$normalized" | grep -qE '(^|[;&|[:space:]])find([[:space:]]|$)' \
    && printf '%s' "$normalized" | grep -qE '(^|[[:space:]])(\./)?\.nightshift/?([[:space:]]|$)' \
    && printf '%s' "$normalized" | grep -qE '(^|[[:space:]])(-delete|-exec)([[:space:]]|$)'; then
    return 0
  fi
  return 1
}

# True when every segment that names the lease only lists or tests it. A pipe, a substitution,
# or an input redirection can carry the contents out, so those stay refused.
ns_hardhat_lease_metadata_only() {
  local cmd="$1" bare seg program in_ns=0 probe
  bare="$(printf '%s' "$cmd" | sed 's/||//g')"
  # shellcheck disable=SC2016 # a literal command substitution, not a bash expansion
  case "$bare" in
    *'|'* | *'`'* | *'$('* | *'<'*) return 1 ;;
  esac
  # A cd into the state directory applies to the next segment. Split on && loses it, and a
  # glob there (.shift-*) would otherwise look like a name that mentions nothing.
  in_ns=0
  while IFS= read -r seg || [ -n "$seg" ]; do
    seg="${seg#"${seg%%[![:space:]]*}"}"
    seg="${seg%"${seg##*[![:space:]]}"}"
    [ -n "$seg" ] || continue
    probe="$seg"
    [ "$in_ns" -eq 1 ] && probe=".nightshift/$seg"
    if ns_hardhat_lease_mentioned "$probe"; then
      program="${seg%%[[:space:]]*}"
      program="${program##*/}"
      case "$program" in
        ls | stat | test | '[' | Get-ChildItem | Get-Item | Test-Path) ;;
        *) return 1 ;;
      esac
    fi
    case "$seg" in
      cd\ * | pushd\ *) ns_hardhat_nightshift_dir_context "$seg" && in_ns=1 ;;
    esac
  done <<EOF
$(printf '%s' "$cmd" | sed -E 's/&&|;/\n/g; s/\|\|/\n/g')
EOF
  return 0
}

# The lease contents stay refused. ls, stat and test on the file do not read them.
ns_hardhat_lease_targeted() {
  ns_hardhat_lease_mentioned "$1" || return 1
  ns_hardhat_lease_metadata_only "$1" && return 1
  return 0
}

ns_hardhat_payload_targets() { # $1 = tool, $2 = raw payload, $3 = command/patch, $4 = predicate
  local targets="" predicate="$4" decoder="" encoded record_type
  if ns_hardhat_is_command_tool "$1"; then
    "$predicate" "$3"
    return
  fi
  case "$1" in
    apply_patch)
      targets="$(printf '%s\n' "$3" \
        | grep -E '^\*\*\* (Add|Update|Delete) File:|^\*\*\* Move to:' 2>/dev/null || true)"
      ;;
    *)
      if [ "${NS_HARDHAT_TARGETS_FOR:-}" = "$2" ]; then
        targets="${NS_HARDHAT_TARGETS:-}"
        decoder="${NS_HARDHAT_TARGETS_DECODER:-}"
      elif command -v jq >/dev/null 2>&1; then
        targets="$(printf '%s' "$2" | jq -r --arg input_path "${NS_HOST_IN_TOOL_INPUT:-.tool_input}" \
          -f "$_ns_hardhat_core_lib/hardhat-core-payload-targets.jq" 2>/dev/null)" || return 2
        decoder=jq
      else
        # No general Bash JSON parser. Missing jq fails closed.
        return 2
      fi
      NS_HARDHAT_TARGETS_FOR="$2"
      NS_HARDHAT_TARGETS="$targets"
      NS_HARDHAT_TARGETS_DECODER="$decoder"
      ;;
  esac
  while IFS= read -r target; do
    [ -n "$target" ] || continue
    if [ -n "$decoder" ]; then
      case "$target" in
        p$'\t'*) target="${target#*$'\t'}" ;;
        c$'\t'*) target="$(ns_hardhat_scrub "${target#*$'\t'}")" ;;
        P$'\t'* | C$'\t'*)
          record_type="${target%%$'\t'*}"
          encoded="${target#*$'\t'}"
          if [ "$decoder" = "jq" ]; then
            target="$(
              printf '%s' "$encoded" | jq -jRr '@base64d' 2>/dev/null || exit
              printf '\034'
            )" || return 2
          else
            return 2
          fi
          target="${target%$'\034'}"
          if [ "$record_type" = "C" ]; then
            target="$(
              ns_hardhat_scrub "$target"
              printf '\034'
            )"
            target="${target%$'\034'}"
          fi
          ;;
        *) return 2 ;;
      esac
    fi
    if "$predicate" "$target"; then return 0; fi
  done <<<"$targets"
  return 1
}

# Bound-worker control plane: forge/delete of the files the gate keys off. The shift policy, the
# remembered defaults and the derived deadline join them: tonight's authority is written before
# arming, so an armed agent that could rewrite it could widen its own permissions.
# punch-list.md may be edited; only a delete/rename of that file is denied, and so is a delete or
# move of the directory the layout keeps the runtime's control files in, which takes them all.
# Regex is a pre-filter. A write is a hit only when the target's canonical absolute path is the
# control file's path in this layout, so // /./ /../ backslashes and absolute twins cannot slip past.
ns_hardhat_control_prefilter() {
  printf '%s' "$1" | grep -qE \
    '(STOP|\.shift-armed|\.ended|\.shift-session|\.shift-worker|work-target|work-mode|shift-policy\.json|shift-defaults\.json|deadline|punch-list\.md|\.?budget\.tsv|\.?item-sessions)' \
    && return 0
  { ns_hardhat_control_dir_word_in "$1" || ns_hardhat_runs_word_in "$1"; } && ns_hardhat_control_delete_verb "$1"
}

# ns_hardhat_control_runs — every run whose control files are guarded, one per line: each run folder
# of a workspace that keeps runs, and the run this session works on. One empty line in an earlier
# layout, where there is only the one place.
ns_hardhat_control_runs() {
  if [ -n "${NS:-}" ] && ns_layout_per_run "$NS" punch-list; then
    { ns_layout_runs "$NS"; [ -z "${NIGHTSHIFT_RUN-}" ] || printf '%s\n' "$NIGHTSHIFT_RUN"; } | LC_ALL=C sort -u
  else
    printf '\n'
  fi
}

# True when the command names the runs folder, or a folder inside it, as a word of its own.
ns_hardhat_runs_word_in() {
  [ -n "${NS:-}" ] && ns_layout_per_run "$NS" punch-list || return 1
  printf '%s' "$1" | grep -qE '(^|[/[:space:];&|()])runs(/|[[:space:];&|()]|$)'
}

# The control files a shift guards, by layout key. A key some layout lacks resolves to nothing.
NS_HH_CONTROL_KEYS='stop armed ended session worker work-target work-mode shift-policy shift-defaults deadline budget punch-list'

# ns_hardhat_control_table_load — resolve, once per hook call, every guarded run's control files
# (`<key> <canonical>` lines in _NS_HH_CTRL_FILES), its item-sessions folder (_NS_HH_CTRL_PREFIX) and
# the folders that hold control files (_NS_HH_CTRL_DIRS). Each candidate word of a command is then a
# lookup instead of a fresh resolution of every run's paths.
_NS_HH_CTRL_LOADED=''
ns_hardhat_control_table_load() {
  local run key path canon rel dir
  [ -z "$_NS_HH_CTRL_LOADED" ] || return 0
  _NS_HH_CTRL_FILES="$NS_HARDHAT_NL"
  _NS_HH_CTRL_PREFIX="$NS_HARDHAT_NL"
  _NS_HH_CTRL_DIRS="$NS_HARDHAT_NL"
  _NS_HH_CTRL_LOADED=1
  [ -n "${NS:-}" ] || return 0
  while IFS= read -r run; do
    for key in $NS_HH_CONTROL_KEYS item-sessions; do
      if [ -n "$run" ]; then
        NIGHTSHIFT_RUN="$run" ns_layout_set path "$NS" "$key" || continue
      else
        ns_layout_set path "$NS" "$key" || continue
      fi
      ns_hardhat_canon_set canon "$path" || continue
      if [ "$key" = item-sessions ]; then
        _NS_HH_CTRL_PREFIX="$_NS_HH_CTRL_PREFIX$canon$NS_HARDHAT_NL"
      else
        _NS_HH_CTRL_FILES="$_NS_HH_CTRL_FILES$key $canon$NS_HARDHAT_NL"
      fi
    done
    if [ -n "$run" ]; then
      dir="$(ns_layout_run_dir "$NS" "$run")" || dir="runs/$run"
      ns_hardhat_canon_set canon "$NS/$dir" && _NS_HH_CTRL_DIRS="$_NS_HH_CTRL_DIRS$canon$NS_HARDHAT_NL"
      ns_hardhat_canon_set canon "$NS/$dir/run" && _NS_HH_CTRL_DIRS="$_NS_HH_CTRL_DIRS$canon$NS_HARDHAT_NL"
    fi
  done <<RUNS
$(ns_hardhat_control_runs)
RUNS
  if ns_hardhat_control_dir_rel rel && ns_hardhat_canon_set canon "$NS/$rel"; then
    _NS_HH_CTRL_DIRS="$_NS_HH_CTRL_DIRS$canon$NS_HARDHAT_NL"
  fi
  if ns_layout_per_run "$NS" punch-list && ns_hardhat_canon_set canon "$NS/runs"; then
    _NS_HH_CTRL_DIRS="$_NS_HH_CTRL_DIRS$canon$NS_HARDHAT_NL"
  fi
}

# ns_hardhat_control_matches <canonical> <key> — status 0 when <canonical> is that control file of
# any guarded run: one run never deletes or forges another run's STOP, marker or lease either.
ns_hardhat_control_matches() {
  ns_hardhat_control_table_load
  case "$_NS_HH_CTRL_FILES" in *"$NS_HARDHAT_NL$2 $1$NS_HARDHAT_NL"*) return 0 ;; esac
  return 1
}

# ns_hardhat_control_key <file name> — the layout key of a control file, printed.
ns_hardhat_control_key() {
  case "$1" in
    STOP) printf 'stop' ;;
    .shift-armed) printf 'armed' ;;
    .ended) printf 'ended' ;;
    .shift-session) printf 'session' ;;
    .shift-worker) printf 'worker' ;;
    budget.tsv | .budget.tsv) printf 'budget' ;;
    item-sessions | .item-sessions) printf 'item-sessions' ;;
    work-target | work-mode | deadline) printf '%s' "$1" ;;
    shift-policy.json) printf 'shift-policy' ;;
    shift-defaults.json) printf 'shift-defaults' ;;
    punch-list.md) printf 'punch-list' ;;
    *) return 1 ;;
  esac
}

# The runtime directory of this layout (run/ in layout 2), as a path relative to the state
# directory; status 1 in a layout that keeps its control files at the top.
ns_hardhat_control_dir_rel() {
  [ -n "${NS:-}" ] || return 1
  ns_layout_rel_set "$1" "$NS" run
}

# True when the command names the runtime directory as a word of its own, bare or under a path.
ns_hardhat_control_dir_word_in() {
  local rel
  ns_hardhat_control_dir_rel rel || return 1
  printf '%s' "$1" | grep -qE "(^|[/[:space:];&|()])$rel/?([[:space:];&|()]|\$)"
}

# True when <candidate> is the runtime directory's bare name, as a command run inside the state
# directory would spell it.
ns_hardhat_control_dir_bare() {
  local rel cand="${1#./}"
  ns_hardhat_control_dir_rel rel || return 1
  [ "${cand%/}" = "$rel" ]
}

# True when <canonical> is the runtime directory itself or, in a workspace that keeps runs, the runs
# folder, a run's folder or a run's own runtime directory: each holds control files.
ns_hardhat_control_dir_hit() {
  ns_hardhat_control_table_load
  case "$_NS_HH_CTRL_DIRS" in *"$NS_HARDHAT_NL$1$NS_HARDHAT_NL"*) return 0 ;; esac
  return 1
}

ns_hardhat_control_delete_verb() {
  printf '%s' "$1" | grep -qE '(^|[;&|()[:space:]])(rm|rmdir|unlink|mv|Remove-Item|Move-Item|Rename-Item)([[:space:]]|$)'
}

ns_hardhat_control_bare_name() {
  case "$1" in
    STOP | .shift-armed | .ended | .shift-session | .shift-worker | budget.tsv | .budget.tsv | item-sessions | .item-sessions | work-target | work-mode \
      | shift-policy.json | shift-defaults.json | deadline | punch-list.md \
      | ./STOP | ./.shift-armed | ./.ended | ./.shift-session | ./.shift-worker \
      | ./work-target | ./work-mode | ./shift-policy.json | ./shift-defaults.json \
      | ./deadline | ./punch-list.md | ./budget.tsv | ./.budget.tsv | ./item-sessions | ./.item-sessions)
      return 0
      ;;
  esac
  return 1
}

# Lexically collapse // /./ /../ on an absolute slash path. Directory need not exist.
ns_hardhat_lex_abs() {
  local p="$1" out="" part rest
  case "$p" in /*) ;; *) return 1 ;; esac
  rest="${p#/}"
  while [ -n "$rest" ]; do
    case "$rest" in
      */*)
        part="${rest%%/*}"
        rest="${rest#*/}"
        ;;
      *)
        part="$rest"
        rest=""
        ;;
    esac
    case "$part" in
      '' | .) continue ;;
      ..) out="${out%/*}" ;;
      *) out="$out/$part" ;;
    esac
  done
  [ -n "$out" ] || out=/
  printf '%s' "$out"
}

# ns_hardhat_canon_set <var> <path> — set <var> to the canonical absolute path of a write target.
# The leaf need not exist; directory symlinks are followed. Relative paths resolve against CWD, then
# PROJECT_DIR. Status 1 when the path cannot be resolved. A directory already resolved in this shell
# is looked up rather than resolved again: a command names many words, and each one is a candidate.
# <var> must not begin with _nshc.
_NS_HH_CD_CACHE=''
ns_hardhat_canon_set() {
  local _nshc_p="$1" _nshc_base _nshc_dir _nshc_leaf _nshc_hit
  _nshc_p="${2//\\//}"
  _nshc_p="${_nshc_p//\"/}"
  _nshc_p="${_nshc_p//\'/}"
  [ -n "$_nshc_p" ] || return 1
  case "$_nshc_p" in
    /*) ;;
    *)
      if [ -n "${CWD:-}" ]; then
        _nshc_base="${CWD%/}"
      elif [ -n "${PROJECT_DIR:-}" ]; then
        _nshc_base="${PROJECT_DIR%/}"
      else
        return 1
      fi
      case "$_nshc_base" in
        /*) ;;
        *)
          [ -n "${PROJECT_DIR:-}" ] || return 1
          _nshc_base="${PROJECT_DIR%/}/$_nshc_base"
          ;;
      esac
      _nshc_p="$_nshc_base/$_nshc_p"
      ;;
  esac
  _nshc_p="$(ns_hardhat_lex_abs "$_nshc_p")" || return 1
  if [ "$_nshc_p" = / ]; then
    printf -v "$1" '/'
    return 0
  fi
  _nshc_leaf="${_nshc_p##*/}"
  _nshc_dir="${_nshc_p%/*}"
  [ -n "$_nshc_dir" ] || _nshc_dir=/
  case "$_NS_HH_CD_CACHE" in
    *"$NS_HARDHAT_NL$_nshc_dir	"*)
      _nshc_hit="${_NS_HH_CD_CACHE#*"$NS_HARDHAT_NL$_nshc_dir	"}"
      _nshc_dir="${_nshc_hit%%"$NS_HARDHAT_NL"*}"
      ;;
    *)
      _nshc_hit="$(cd -P "$_nshc_dir" >/dev/null 2>&1 && pwd -P)" || return 1
      _NS_HH_CD_CACHE="$_NS_HH_CD_CACHE$NS_HARDHAT_NL$_nshc_dir	$_nshc_hit$NS_HARDHAT_NL"
      _nshc_dir="$_nshc_hit"
      ;;
  esac
  if [ "$_nshc_dir" = / ]; then
    printf -v "$1" '/%s' "$_nshc_leaf"
  else
    printf -v "$1" '%s/%s' "$_nshc_dir" "$_nshc_leaf"
  fi
}

# Canonical absolute path of a write target, printed. ns_hardhat_canon_set says how it resolves.
ns_hardhat_canon_write_target() {
  local out
  [ -n "$1" ] || return 1
  ns_hardhat_canon_set out "$1" || return 1
  printf '%s' "$out"
}

# Absolute lexical path for walking components. Does not follow symlinks.
ns_hardhat_lex_write_target() {
  local p="$1" base
  [ -n "$p" ] || return 1
  p="$(printf '%s' "$p" | sed "s#\\\\#/#g; s#[\"']##g")"
  [ -n "$p" ] || return 1
  case "$p" in
    /*) ;;
    *)
      if [ -n "${CWD:-}" ]; then
        base="${CWD%/}"
      elif [ -n "${PROJECT_DIR:-}" ]; then
        base="${PROJECT_DIR%/}"
      else
        return 1
      fi
      case "$base" in
        /*) ;;
        *)
          [ -n "${PROJECT_DIR:-}" ] || return 1
          base="${PROJECT_DIR%/}/$base"
          ;;
      esac
      p="$base/$p"
      ;;
  esac
  ns_hardhat_lex_abs "$p"
}

ns_hardhat_rules_expected() {
  [ -n "${NS:-}" ] || return 1
  ns_hardhat_canon_write_target "$(ns_layout_path "$NS" rules)"
}

ns_hardhat_parking_expected() {
  [ -n "${NS:-}" ] || return 1
  ns_hardhat_canon_write_target "$(ns_layout_path "$NS" parking-lot)"
}

# Follow one symlink hop to a canonical write target. Missing or non-link: empty.
ns_hardhat_follow_symlink() {
  local p="$1" dest dir
  [ -n "$p" ] && [ -L "$p" ] || return 1
  dest="$(readlink "$p")" || return 1
  [ -n "$dest" ] || return 1
  case "$dest" in
    /*) ns_hardhat_canon_write_target "$dest" ;;
    *)
      dir="${p%/*}"
      [ -n "$dir" ] || dir=/
      ns_hardhat_canon_write_target "$dir/$dest"
      ;;
  esac
}

# True when this write target, or any symlink/junction on the way to it, is the rules file.
ns_hardhat_write_target_reaches_rules() {
  local raw="$1" rules lex acc rest part hop canon
  rules="$(ns_hardhat_rules_expected)" || return 1
  canon="$(ns_hardhat_canon_write_target "$raw")" || return 1
  [ "$canon" = "$rules" ] && return 0
  hop="$(ns_hardhat_follow_symlink "$canon")" && [ "$hop" = "$rules" ] && return 0
  lex="$(ns_hardhat_lex_write_target "$raw")" || return 1
  rest="${lex#/}"
  acc=""
  while [ -n "$rest" ]; do
    case "$rest" in
      */*)
        part="${rest%%/*}"
        rest="${rest#*/}"
        ;;
      *)
        part="$rest"
        rest=""
        ;;
    esac
    case "$part" in
      '' | .) continue ;;
      ..) acc="${acc%/*}" ;;
      *) acc="$acc/$part" ;;
    esac
    [ -n "$acc" ] || acc=/
    hop="$(ns_hardhat_follow_symlink "$acc")" || continue
    [ "$hop" = "$rules" ] && return 0
  done
  return 1
}

# Sole target is the live parking lot, or a file under its decisions folder, and no
# intermediate reaches the rules file.
ns_hardhat_is_real_parking_lot() {
  local raw="$1" canon parking parked
  ns_hardhat_write_target_reaches_rules "$raw" && return 1
  canon="$(ns_hardhat_canon_write_target "$raw")" || return 1
  parking="$(ns_hardhat_parking_expected)" || parking=""
  if [ -n "$parking" ] && [ "$canon" = "$parking" ]; then
    return 0
  fi
  parked="$(ns_layout_path "$NS" parked 2>/dev/null)" || return 1
  parked="$(ns_hardhat_canon_write_target "$parked")" || return 1
  case "$canon" in
    "$parked" | "$parked"/*) return 0 ;;
  esac
  return 1
}

# Print the >> target of a sole literal append. Anything else fails.
# No general shell parser: substitutions, lists, pipes, extra redirects, and
# globs keep today's refusal.
ns_hardhat_literal_append_target() {
  local status
  case "$1" in
    *'>>'*) ;;
    *) return 1 ;;
  esac
  {
    IFS= read -r status || status=ERR
    if [ "$status" = OK ]; then
      LC_ALL=C cat
      return 0
    fi
  } < <(_ns_hardhat_scan_feed "$1" append)
  _ns_hardhat_literal_append_target_chars "$1"
}

_ns_hardhat_literal_append_target_chars() {
  local s="$1"
  local i=0 n q="" c next
  local appends=0 extra_redir=0 extras=0
  local target="" collecting=0 word="" first=""
  n=${#s}
  while [ "$i" -lt "$n" ]; do
    c="${s:$i:1}"
    next="${s:$((i + 1)):1}"
    if [ -n "$q" ]; then
      if [ "$c" = $'\\' ] && [ "$q" = '"' ]; then
        i=$((i + 2))
        continue
      fi
      if [ "$c" = "$q" ]; then
        q=""
        i=$((i + 1))
        continue
      fi
      if [ "$q" = '"' ]; then
        case "$c" in
          '$' | '`') return 1 ;;
        esac
      fi
      i=$((i + 1))
      continue
    fi
    case "$c" in
      "'" | '"')
        if [ "$collecting" -eq 1 ]; then
          q="$c"
          i=$((i + 1))
          while [ "$i" -lt "$n" ] && [ "${s:$i:1}" != "$q" ]; do
            if [ "$q" = '"' ]; then
              case "${s:$i:1}" in
                '$' | '`') return 1 ;;
              esac
            fi
            word="$word${s:$i:1}"
            i=$((i + 1))
          done
          [ "$i" -ge "$n" ] && return 1
          target="$word"
          collecting=0
          word=""
          q=""
          i=$((i + 1))
          continue
        fi
        q="$c"
        i=$((i + 1))
        continue
        ;;
      '$' | '`' | '(') return 1 ;;
    esac
    if [ "$c" = '>' ] && [ "$next" = '>' ]; then
      appends=$((appends + 1))
      collecting=1
      word=""
      i=$((i + 2))
      while [ "$i" -lt "$n" ]; do
        case "${s:$i:1}" in
          ' ' | $'\t') i=$((i + 1)) ;;
          *) break ;;
        esac
      done
      continue
    fi
    if [ "$c" = '>' ]; then
      extra_redir=$((extra_redir + 1))
      i=$((i + 1))
      continue
    fi
    if [ "$c" = '<' ] && [ "$next" = '<' ]; then
      collecting=0
      i=$((i + 2))
      continue
    fi
    if [ "$c" = '<' ]; then
      extra_redir=$((extra_redir + 1))
      i=$((i + 1))
      continue
    fi
    case "$c" in
      '|' | ';')
        extras=$((extras + 1))
        collecting=0
        i=$((i + 1))
        continue
        ;;
      '&')
        extras=$((extras + 1))
        collecting=0
        if [ "$next" = '&' ]; then
          i=$((i + 2))
        else
          i=$((i + 1))
        fi
        continue
        ;;
    esac
    if [ "$collecting" -eq 1 ]; then
      case "$c" in
        ' ' | $'\t' | $'\n')
          if [ -n "$word" ]; then
            target="$word"
            collecting=0
            word=""
          fi
          i=$((i + 1))
          continue
          ;;
      esac
      word="$word$c"
      i=$((i + 1))
      continue
    fi
    i=$((i + 1))
  done
  [ -n "$q" ] && return 1
  [ "$appends" -eq 1 ] || return 1
  [ "$extra_redir" -eq 0 ] || return 1
  [ "$extras" -eq 0 ] || return 1
  [ -n "$target" ] || target="$word"
  [ -n "$target" ] || return 1
  case "$target" in
    *'*'* | *'?'* | *'['*) return 1 ;;
  esac
  first="${s#"${s%%[![:space:]]*}"}"
  first="${first%%[[:space:]]*}"
  case "$first" in
    echo | printf | cat) ;;
    \' | \'*) ;;
    \" | \"*) ;;
    *) return 1 ;;
  esac
  printf '%s' "$target"
}

ns_hardhat_command_is_inert_parking_append() {
  local target
  target="$(ns_hardhat_literal_append_target "$1")" || return 1
  ns_hardhat_is_real_parking_lot "$target"
}

ns_hardhat_collect_one() {
  NS_HARDHAT_COLLECTED="${NS_HARDHAT_COLLECTED}$1$NS_HARDHAT_NL"
  return 1
}

ns_hardhat_file_tool_is_inert_parking() {
  local t count=0
  NS_HARDHAT_COLLECTED=""
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_collect_one
  while IFS= read -r t; do
    [ -n "$t" ] || continue
    count=$((count + 1))
    ns_hardhat_is_real_parking_lot "$t" || return 1
  done <<EOF
$NS_HARDHAT_COLLECTED
EOF
  [ "$count" -eq 1 ]
}

ns_hardhat_is_inert_parking_lot_write() {
  if ns_hardhat_is_command_tool "$1"; then
    ns_hardhat_command_is_inert_parking_append "$3"
  else
    ns_hardhat_file_tool_is_inert_parking "$1" "$2" "$3"
  fi
}

ns_hardhat_control_rewrite_hit() {
  local prefix key
  ns_hardhat_control_table_load
  while IFS= read -r prefix; do
    [ -n "$prefix" ] || continue
    case "$1" in "$prefix" | "$prefix"/*) return 0 ;; esac
  done <<PREFIXES
$_NS_HH_CTRL_PREFIX
PREFIXES
  for key in $NS_HH_CONTROL_KEYS; do
    [ "$key" != punch-list ] || continue
    ns_hardhat_control_matches "$1" "$key" && return 0
  done
  return 1
}

ns_hardhat_control_list_hit() {
  ns_hardhat_control_matches "$1" punch-list
}

ns_hardhat_control_candidates() {
  printf '%s\n' "$1" | tr ';|&()<>' '\n' | tr -s '[:space:]' '\n'
}

ns_hardhat_control_candidate_hits() {
  local cand="$1" full="$2" canon leaf rel key path
  leaf="${cand##*/}"
  leaf="${leaf#./}"
  if ns_hardhat_control_bare_name "$cand" && ns_hardhat_nightshift_dir_context "$full"; then
    key="$(ns_hardhat_control_key "$leaf")" && [ -n "${NS:-}" ] && ns_layout_set path "$NS" "$key" &&
      ns_hardhat_canon_set canon "$path" || return 1
  elif ns_hardhat_control_dir_bare "$cand" && ns_hardhat_nightshift_dir_context "$full"; then
    ns_hardhat_control_dir_rel rel || return 1
    ns_hardhat_canon_set canon "$NS/$rel" || return 1
  else
    ns_hardhat_canon_set canon "$cand" || return 1
  fi
  ns_hardhat_control_rewrite_hit "$canon" && return 0
  { ns_hardhat_control_list_hit "$canon" || ns_hardhat_control_dir_hit "$canon"; } \
    && ns_hardhat_control_delete_verb "$full"
}

# A write target that still holds a variable counts by its file name: rm "$NS/.shift-armed"
# cannot be canonicalised, and the name is enough.
ns_hardhat_control_write_hit() {
  local target="$1" full="$2" leaf
  case "$target" in
    *'$'* | *'`'*)
      leaf="${target##*/}"
      leaf="${leaf#./}"
      leaf="${leaf%/}"
      case "$leaf" in
        punch-list.md)
          ns_hardhat_control_delete_verb "$full"
          return
          ;;
      esac
      ns_hardhat_control_key "$leaf" >/dev/null && return 0
      return 1
      ;;
  esac
  ns_hardhat_control_candidate_hits "$target" "$full"
}

# Words in a note are not writes. Only a redirection target, or a path given to a writing
# command, is judged — and a bare path from a file tool is already that target.
ns_hardhat_control_targeted() {
  local normalized target
  normalized="$(printf '%s' "$1" | sed "s#\\\\#/#g; s#[\"']##g")"
  ns_hardhat_control_prefilter "$normalized" || return 1
  [ -n "${NS:-}" ] || return 1
  ns_hardhat_control_table_load
  while IFS= read -r target; do
    [ -n "$target" ] || continue
    target="$(printf '%s' "$target" | sed 's#\\#/#g; s#["'\'']##g')"
    [ -n "$target" ] || continue
    ns_hardhat_control_write_hit "$target" "$normalized" && return 0
  done <<EOF
$(ns_hardhat_command_write_targets "$1")
EOF
  return 1
}

ns_hardhat_payload_targets_control() {
  ! ns_list_has "$1" "${NS_HOST_QUESTION_TOOLS:-}" || return 1
  case "$1" in
    Read | Grep | Glob | LS | WebFetch | WebSearch | Task | TodoWrite | NotebookRead)
      return 1
      ;;
    *read* | *Read*)
      return 1
      ;;
  esac
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_control_targeted
}

# True when a collected file-tool path, or a sole literal append, reaches the rules file.
ns_hardhat_payload_write_reaches_rules() {
  local t
  if ns_hardhat_is_command_tool "$1"; then
    t="$(ns_hardhat_literal_append_target "$3")" || return 1
    ns_hardhat_write_target_reaches_rules "$t"
    return
  fi
  NS_HARDHAT_COLLECTED=""
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_collect_one
  while IFS= read -r t; do
    [ -n "$t" ] || continue
    ns_hardhat_write_target_reaches_rules "$t" && return 0
  done <<EOF
$NS_HARDHAT_COLLECTED
EOF
  return 1
}

ns_hardhat_payload_targets_rules() {
  if ns_hardhat_readonly_tool "$1"; then
    return 1
  fi
  case "$1" in
    *read* | *Read*) return 1 ;;
  esac
  if ns_hardhat_is_inert_parking_lot_write "$1" "$2" "$3"; then
    return 1
  fi
  ns_hardhat_payload_write_reaches_rules "$1" "$2" "$3" && return 0
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_rules_targeted
}

ns_hardhat_payload_targets_lease() {
  local rc
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_lease_targeted
  rc=$?
  [ "$rc" -eq 0 ] && return 0
  [ "$rc" -eq 2 ] || return 1
  # If toolDeny cannot be read exactly, unknown local tools fail closed rather than letting a
  # helper conversation address the lease through an opaque payload.
  ! ns_list_has "$1" "${NS_HOST_QUESTION_TOOLS:-}" || return 1
  case "$1" in
    WebFetch | WebSearch | Task | TodoWrite) return 1 ;;
    *) return 0 ;;
  esac
}

NS_HARDHAT_NL='
'
NS_HARDHAT_STRIPPED=""

# ns_hardhat_heredoc_is_data_write <opening-line> — true when the here-document this line opens
# is written to a file rather than handed to something that runs it.
#
# Quoting a delimiter stops the outer shell from expanding the body. It does not stop `bash` from
# executing what it reads, so the exemption has to know the consumer, not just the quoting. Only
# `cat` and `tee` qualify, and only on a line that is one plain command with one here-document:
# no pipeline, no command list, no background, no substitution, and no `$` at all, so the file
# being written is literally on the line the guards already inspect.
ns_hardhat_heredoc_is_data_write() {
  local line="$1" trimmed word
  case "$line" in
    *'<<'*'<<'*) return 1 ;;
  esac
  # The body goes to the command the heredoc is on: after `&&`, `||` or `;`, that is the last
  # one in the list. Earlier commands are inspected as the opening line, which is always kept.
  line="${line##*&&}"
  line="${line##*||}"
  line="${line##*;}"
  case "$line" in
    *'<<'*) ;;
    *) return 1 ;;
  esac
  case "$line" in
    *'|'* | *';'* | *'&'* | *'`'* | *'$'* | *'('*) return 1 ;;
  esac
  trimmed="${line#"${line%%[! 	]*}"}"
  word="${trimmed%%[ 	]*}"
  case "$word" in
    cat | tee) return 0 ;;
    *) return 1 ;;
  esac
}

# ns_hardhat_strip_quoted_heredocs <command> — the same command with the body of every quoted
# here-document that is written to a file replaced by a placeholder.
#
# A quoted delimiter on a `cat` or `tee` write means the words inside are the file being written
# rather than a command. Reading that body as code makes the product unwritable from inside a
# shift: a page explaining the elevation categories reads as a request for one, and a note naming
# a control file reads as an attempt to rewrite it.
#
# Every other consumer keeps its body under inspection. `bash <<'EOF'`, a producer piped into an
# interpreter, `eval`, `source` and anything the classifier does not recognise are all commands
# that run their input, and a quoted delimiter changes nothing about that.
#
# The line that opens the heredoc is kept either way, so the redirection target is inspected
# whatever the body says — writing a protected file is caught by where it writes, not by what it
# says. An unquoted delimiter is left alone, because that body is expanded and a command
# substitution in it really does run. So is an unterminated one: a body with no visible end is
# not skipped.
ns_hardhat_strip_quoted_heredocs() {
  local input="$1" out="" line delim="" body_open=0 strip_body=0 found stripped
  NS_HARDHAT_STRIPPED="$input"
  case "$input" in
    *'<<'*) ;;
    *) return 0 ;;
  esac
  while IFS= read -r line || [ -n "$line" ]; do
    if [ "$body_open" -eq 1 ]; then
      stripped="${line#"${line%%[! 	]*}"}"
      if [ "$stripped" = "$delim" ] || [ "$line" = "$delim" ]; then
        body_open=0
        out="$out$line$NS_HARDHAT_NL"
        continue
      fi
      [ "$strip_body" -eq 1 ] || out="$out$line$NS_HARDHAT_NL"
      continue
    fi
    out="$out$line$NS_HARDHAT_NL"
    found="$(printf '%s' "$line" | sed -n \
      -e "s/.*<<-\{0,1\}[[:space:]]*'\([^']*\)'.*/\1/p" \
      -e 's/.*<<-\{0,1\}[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
    if [ -n "$found" ]; then
      delim="$found"
      body_open=1
      if ns_hardhat_heredoc_is_data_write "$line"; then
        strip_body=1
        out="${out}NIGHTSHIFT_HEREDOC_BODY$NS_HARDHAT_NL"
      else
        strip_body=0
      fi
    fi
  done <<NS_HEREDOC_SCAN
$input
NS_HEREDOC_SCAN
  if [ "$body_open" -eq 1 ]; then
    return 0
  fi
  case "$input" in
    *"$NS_HARDHAT_NL") NS_HARDHAT_STRIPPED="$out" ;;
    *) NS_HARDHAT_STRIPPED="${out%"$NS_HARDHAT_NL"}" ;;
  esac
}

ns_hardhat_scrub() {
  ns_hardhat_strip_quoted_heredocs "$1"
  ns_hardhat_scrub_options "$NS_HARDHAT_STRIPPED"
}

ns_hardhat_scrub_options() {
  local status
  case "$1" in
    *-m*) ;;
    *) printf '%s' "$1"; return 0 ;;
  esac
  {
    IFS= read -r status || status=ERR
    if [ "$status" = OK ]; then
      LC_ALL=C cat
      return 0
    fi
  } < <(_ns_hardhat_scan_feed "$1" scrub)
  _ns_hardhat_scrub_options_chars "$1"
}

_ns_hardhat_scrub_options_chars() {
  local input="$1" output="" length i=0 j k option_length quote char previous next dynamic closed start
  length="${#input}"
  while [ "$i" -lt "$length" ]; do
    start=$i
    option_length=0
    while [ "$i" -lt "$length" ]; do
      if [ "$i" -eq 0 ]; then previous=""; else previous="${input:$((i - 1)):1}"; fi
      option_length=0
      case "$previous" in
        '' | ' ' | $'\t' | $'\n')
          if [ "${input:$i:9}" = "--message" ]; then
            next="${input:$((i + 9)):1}"
            case "$next" in '' | '=' | ' ' | $'\t' | $'\n' | "'" | '"') option_length=9 ;; esac
          elif [ "${input:$i:2}" = "-m" ]; then
            next="${input:$((i + 2)):1}"
            case "$next" in '' | '=' | ' ' | $'\t' | $'\n' | "'" | '"') option_length=2 ;; esac
          fi
          ;;
      esac
      [ "$option_length" -gt 0 ] && break
      i=$((i + 1))
    done
    if [ "$i" -gt "$start" ]; then
      output="${output}${input:$start:$((i - start))}"
    fi
    [ "$i" -ge "$length" ] && break
    [ "$option_length" -gt 0 ] || continue

    j=$((i + option_length))
    [ "${input:$j:1}" = "=" ] && j=$((j + 1))
    while [ "$j" -lt "$length" ]; do
      case "${input:$j:1}" in ' ' | $'\t' | $'\n') j=$((j + 1)) ;; *) break ;; esac
    done
    quote="${input:$j:1}"
    case "$quote" in
      "'")
        k=$((j + 1))
        while [ "$k" -lt "$length" ] && [ "${input:$k:1}" != "'" ]; do k=$((k + 1)); done
        if [ "$k" -lt "$length" ]; then
          output="${output}${input:$i:$((j - i))}MSG"
          i=$((k + 1))
          continue
        fi
        ;;
      '"')
        k=$((j + 1))
        dynamic=0
        closed=0
        while [ "$k" -lt "$length" ]; do
          char="${input:$k:1}"
          if [ "$char" = "\\" ]; then
            k=$((k + 2))
            continue
          fi
          if [ "$char" = '"' ]; then closed=1; break; fi
          if [ "$char" = '`' ] \
            || { [ "$char" = '$' ] && [ "${input:$((k + 1)):1}" = '(' ]; }; then
            dynamic=1
          fi
          k=$((k + 1))
        done
        if [ "$closed" -eq 1 ]; then
          if [ "$dynamic" -eq 1 ]; then
            output="${output}${input:$i:$((k - i + 1))}"
          else
            output="${output}${input:$i:$((j - i))}MSG"
          fi
          i=$((k + 1))
          continue
        fi
        ;;
    esac
    output="${output}${input:$i:1}"
    i=$((i + 1))
  done
  printf '%s' "$output"
}

ns_hardhat_rules_has() {
  [ -n "${TOOL_RULES:-}" ] || return 1
  ns_rules_map_has "$TOOL_RULES" "$1"
}

ns_hardhat_rules_msg() {
  ns_rules_map_msg "$TOOL_RULES" "$1"
}

# ns_hardhat_tool_rules_message <project> — why the tool rules cannot run: the reader's own reason
# when the whole rules file cannot be read, so the owner is sent to what is wrong, or a toolDeny
# that is not an object of strings.
ns_hardhat_tool_rules_message() {
  local reason
  if ! reason="$(ns_rules_check "$1")"; then
    printf 'BLOCKED: %s cannot be read (%s), so the tool rules cannot run. Fix it or run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex).' \
      "$(ns_hardhat_state_name rules)" "${reason:-unreadable}"
    return 0
  fi
  printf 'BLOCKED: toolDeny is not a JSON object of string values, so the tool rules cannot run. Fix %s or run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex).' \
    "$(ns_hardhat_state_name rules)"
}

ns_hardhat_tool_deny_broken() {
  [ -n "${TOOL_RULES:-}" ] || return 1
  case "$TOOL_RULES" in
    __nightshift_invalid_tool_rules__ | __nightshift_tool_rules_parser_missing__) return 0 ;;
  esac
  ! ns_rules_map_parse "$TOOL_RULES"
}

ns_hardhat_tool_deny_reason() {
  local m
  [ -n "$1" ] && ns_hardhat_rules_has "$1" || return 1
  m="$(ns_hardhat_rules_msg "$1")"
  [ -n "$m" ] || return 1
  printf '%s' "$m"
}

ns_hardhat_required_tool_deny_reason() {
  if ! ns_hardhat_rules_has "$1"; then
    printf '%s' "BLOCKED: toolDeny is missing the required '$1' entry. Add that exact host tool name to $(ns_hardhat_state_name rules) with a denial message, or use an empty string to allow it; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex) to review the current template."
    return 0
  fi
  ns_hardhat_tool_deny_reason "$1"
}

ns_hardhat_git_verb() {
  printf '%s' "$1" | grep -qE "(^|[^[:alnum:]_-])git([^[:alnum:]]|$)" \
    && printf '%s' "$1" | grep -qE "(^|[^[:alnum:]_-])$2([^[:alnum:]]|$)"
}

ns_hardhat_is_git_write() {
  ns_hardhat_git_verb "$1" add || ns_hardhat_git_verb "$1" commit \
    || ns_hardhat_git_verb "$1" tag || ns_hardhat_git_verb "$1" remote
}

ns_hardhat_is_commit() {
  ns_hardhat_git_verb "$1" commit
}

# Print command substitutions and backtick substitutions from one line, space-separated.
# One level, no nesting. What remains of a data body is the part the shell actually runs.
ns_hardhat_substitutions() {
  local line="$1" out="" inner prefix bt='`'
  while [ -n "$line" ]; do
    # shellcheck disable=SC2016 # a literal command substitution, not a bash expansion
    case "$line" in
      *'$('*)
        prefix=${line%%'$('*}
        line=${line#"$prefix"}
        line=${line#'$('}
        inner=${line%%')'*}
        [ "$inner" != "$line" ] || break
        out="${out:+$out }\$($inner)"
        line=${line#"$inner"}
        line=${line#')'}
        ;;
      *"$bt"*)
        prefix=${line%%"$bt"*}
        line=${line#"$prefix"}
        line=${line#"$bt"}
        inner=${line%%"$bt"*}
        [ "$inner" != "$line" ] || break
        out="${out:+$out }${bt}${inner}${bt}"
        line=${line#"$inner"}
        line=${line#"$bt"}
        ;;
      *) break ;;
    esac
  done
  printf '%s' "$out"
}

# ns_hardhat_reduce_data_heredocs <command> — a cat or tee write keeps its target and loses
# the body. A quoted body is data. An unquoted body is data except the substitutions the
# shell expands. Anything else, including an unterminated body, is left under inspection.
ns_hardhat_reduce_data_heredocs() {
  local input="$1" out="" line delim="" body_open=0 strip_body=0 keep_subs=0 found kept stripped
  case "$input" in
    *'<<'*) ;;
    *) printf '%s' "$input"; return 0 ;;
  esac
  while IFS= read -r line || [ -n "$line" ]; do
    if [ "$body_open" -eq 1 ]; then
      stripped="${line#"${line%%[! 	]*}"}"
      if [ "$stripped" = "$delim" ] || [ "$line" = "$delim" ]; then
        body_open=0
        out="$out$line$NS_HARDHAT_NL"
        continue
      fi
      if [ "$keep_subs" -eq 1 ]; then
        kept="$(ns_hardhat_substitutions "$line")"
        [ -z "$kept" ] || out="$out$kept$NS_HARDHAT_NL"
      elif [ "$strip_body" -eq 0 ]; then
        out="$out$line$NS_HARDHAT_NL"
      fi
      continue
    fi
    out="$out$line$NS_HARDHAT_NL"
    found="$(printf '%s' "$line" | sed -n \
      -e "s/.*<<-\{0,1\}[[:space:]]*'\([^']*\)'.*/\1/p" \
      -e 's/.*<<-\{0,1\}[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
    keep_subs=0
    strip_body=0
    if [ -n "$found" ]; then
      delim="$found"
      body_open=1
      if ns_hardhat_heredoc_is_data_write "$line"; then
        strip_body=1
        out="${out}NIGHTSHIFT_HEREDOC_BODY$NS_HARDHAT_NL"
      fi
      continue
    fi
    found="$(printf '%s' "$line" | sed -n \
      's/.*<<-\{0,1\}[[:space:]]*\([A-Za-z_][A-Za-z0-9_]*\).*/\1/p' | head -n1)"
    if [ -n "$found" ] && ns_hardhat_heredoc_is_data_write "$line"; then
      delim="$found"
      body_open=1
      keep_subs=1
    fi
  done <<NS_ELEV_HEREDOC
$input
NS_ELEV_HEREDOC
  if [ "$body_open" -eq 1 ]; then
    printf '%s' "$input"
    return 0
  fi
  case "$input" in
    *"$NS_HARDHAT_NL") printf '%s' "$out" ;;
    *) printf '%s' "${out%"$NS_HARDHAT_NL"}" ;;
  esac
}

# Drop the literal arguments of a command that prints or searches. Substitutions and
# redirections stay. A later command on the same line, after a separator, is itself again.
ns_hardhat_mask_data_line() {
  local line="$1" out="" tok data=0 redir=0 base
  ns_hardhat_split_tokens "$line" || { printf '%s' "$line"; return 0; }
  [ "${#__ns_hh_tok[@]}" -gt 0 ] || { printf '%s' "$line"; return 0; }
  for tok in "${__ns_hh_tok[@]}"; do
    case "$tok" in
      '|' | '||' | ';' | '&&' | '&')
        data=0
        redir=0
        out="${out:+$out }$tok"
        continue
        ;;
    esac
    if [ "$redir" -eq 1 ]; then
      out="${out:+$out }$tok"
      redir=0
      continue
    fi
    case "$tok" in
      '>' | '>>' | '<' | '<<' | '<<-')
        out="${out:+$out }$tok"
        redir=1
        continue
        ;;
    esac
    if [ "$data" -eq 1 ]; then
      # shellcheck disable=SC2016 # a literal command substitution, not a bash expansion
      case "$tok" in
        *'$('* | *'`'*) out="${out:+$out }$tok" ;;
      esac
      continue
    fi
    case "$tok" in
      *=*)
        out="${out:+$out }$tok"
        continue
        ;;
    esac
    out="${out:+$out }$tok"
    base="${tok##*/}"
    case "$base" in
      echo | printf | grep | rg | egrep | fgrep) data=1 ;;
    esac
  done
  printf '%s' "$out"
}

ns_hardhat_mask_data_words() {
  local input="$1" out="" line masked
  while IFS= read -r line || [ -n "$line" ]; do
    masked="$(ns_hardhat_mask_data_line "$line")"
    out="$out$masked$NS_HARDHAT_NL"
  done <<NS_ELEV_MASK
$input
NS_ELEV_MASK
  case "$input" in
    *"$NS_HARDHAT_NL") printf '%s' "$out" ;;
    *) printf '%s' "${out%"$NS_HARDHAT_NL"}" ;;
  esac
}

# A project install is not a global one: uv pip, and pip or python -m pip under .venv or venv.
ns_hardhat_elevation_exempt_project_pip() {
  printf '%s' "$1" | sed -E \
    -e 's#(^|[;&|([:space:]])(\./)?(\.venv|venv)/bin/python[0-9.]*[[:space:]]+-m[[:space:]]+pip3?#\1nsvenv#g' \
    -e 's#(^|[;&|([:space:]])(\./)?(\.venv|venv)/bin/pip3?#\1nsvenv#g' \
    -e 's#(^|[;&|([:space:]])uv[[:space:]]+pip3?#\1uv-tool#g'
}

# The text the elevation patterns see: data bodies and data arguments removed, project
# installs renamed so a global-install pattern cannot claim them.
ns_hardhat_elevation_prepare() {
  local text
  text="$(ns_hardhat_reduce_data_heredocs "$1")"
  text="$(ns_hardhat_mask_data_words "$text")"
  ns_hardhat_elevation_exempt_project_pip "$text"
}

# A container payload is the containers category's business. The outer verb stays so that
# category still matches; the words inside run or exec do not reach the others.
# sh -c and eval outside a payload are left for ns_hardhat_elevation_inner.
ns_hardhat_elevation_without_payload() {
  printf '%s' "$1" | sed -E \
    -e 's/(docker|podman|nerdctl)[[:space:]]+(run|exec)[[:space:]][^;&|]*/\1 \2/g' \
    -e 's/docker[[:space:]]+compose[[:space:]]+(run|exec)[[:space:]][^;&|]*/docker compose \1/g' \
    -e 's/docker-compose[[:space:]]+(run|exec)[[:space:]][^;&|]*/docker-compose \1/g'
}

# Print a simple quoted payload after eval or a shell -c, or nothing.
# Hardening only: one pair of quotes, no nested parser, not a sandbox.
ns_hardhat_elevation_inner() {
  local s="$1" inner
  printf '%s' "$s" | grep -qE '(^|[;&|()[:space:]])(eval|[A-Za-z0-9./_-]*sh[[:space:]]+-[a-zA-Z]*c)[[:space:]]' || return 1
  inner="$(printf '%s' "$s" | sed -n "s/.*eval[[:space:]]\{1,\}'\([^']*\)'.*/\1/p")"
  [ -n "$inner" ] && { printf '%s' "$inner"; return 0; }
  inner="$(printf '%s' "$s" | sed -n 's/.*eval[[:space:]]\{1,\}"\([^"]*\)".*/\1/p')"
  [ -n "$inner" ] && { printf '%s' "$inner"; return 0; }
  inner="$(printf '%s' "$s" | sed -n "s/.*[A-Za-z0-9./_-]*sh[[:space:]]\{1,\}-[a-zA-Z]*c[[:space:]]\{1,\}'\([^']*\)'.*/\1/p")"
  [ -n "$inner" ] && { printf '%s' "$inner"; return 0; }
  inner="$(printf '%s' "$s" | sed -n 's/.*[A-Za-z0-9./_-]*sh[[:space:]]\{1,\}-[a-zA-Z]*c[[:space:]]\{1,\}"\([^"]*\)".*/\1/p')"
  [ -n "$inner" ] && { printf '%s' "$inner"; return 0; }
  return 1
}

# Print a deny reason when the command needs an elevation category this shift does not allow,
# or return 1 to allow. Uses globals: SCRUBBED PROJECT_DIR
#
# Elevation gates creating system state, never using what already runs: the category patterns come
# from rules.elevation (or the shipped defaults) through ns_policy_elevation_pattern, which the
# permission preflight reads too, so the guard and the preflight can never disagree about what a
# command needs. Whether tonight lifts a deny is the resolver's answer alone — ns_policy_allowed
# carries the whole precedence table, including the exact-plan binding — so this reads a status
# and writes the sentence the agent acts on. A pattern the owner broke denies rather than lapses.
# A simple eval / sh -c quoted payload is matched as well as the outer text; that is hardening,
# not isolation — a determined rewrite still gets through.
ns_hardhat_elevation_reason() {
  local _cat _pat _rc _reason _patterns _subject _inner _full _free
  _full="$(ns_hardhat_elevation_prepare "$SCRUBBED")"
  _free="$(ns_hardhat_elevation_without_payload "$_full")"
  _inner="$(ns_hardhat_elevation_inner "$_free" || true)"
  [ -n "$_inner" ] && _free="$_free $_inner"
  _inner="$(ns_hardhat_elevation_inner "$_full" || true)"
  [ -n "$_inner" ] && _full="$_full $_inner"
  # One parse of the rules for all five categories; each line is category<TAB>pattern.
  _patterns="$(ns_policy_elevation_patterns "$PROJECT_DIR")" || return 1
  while IFS="$(printf '\t')" read -r _cat _pat; do
    if [ -z "$_cat" ] || [ -z "$_pat" ]; then
      continue
    fi
    valid_ere "$_pat" || {
      printf '%s' "BLOCKED: elevation.$_cat.pattern is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in $(ns_hardhat_state_name rules)."
      return 0
    }
    if [ "$_cat" = containers ]; then
      _subject="$_full"
    else
      _subject="$_free"
    fi
    printf '%s' "$_subject" | grep -qE "$_pat" || continue
    ns_policy_allowed "$PROJECT_DIR" "$_cat" "$SCRUBBED"
    _rc=$?
    [ "$_rc" -eq 0 ] && continue
    _reason="BLOCKED: this command needs the '$_cat' elevation category, which is denied for this shift."
    if [ "$_rc" -eq 2 ]; then
      printf '%s' "$_reason An exact-plan allowance exists but this command is not one of its approved commands."
    else
      printf '%s' "$_reason The owner allows it in $(ns_hardhat_state_name rules) (elevation.$_cat.policy) or for one shift in shift-policy.json before arming. Park the item in $(ns_hardhat_state_name parking-lot) as \"needs allowance: $_cat\" and keep working."
    fi
    return 0
  done <<EOF
$_patterns
EOF
  return 1
}

# Print a deny reason for a Bash-like command, or return 1 to allow.
# Uses globals: SCRUBBED CMD CWD PROJECT_DIR PROTECTED_DIRS EXPECTED_EMAIL
# NEVER_COMMIT_PATTERNS FORBIDDEN_COMMANDS
ns_hardhat_command_reason() {
  local _p _name _pat d _tok _dirs _toks REPO email _scope _diff _verb _pathfile _pathrc _hit
  for _p in "FORBIDDEN_COMMANDS:$FORBIDDEN_COMMANDS" "NEVER_COMMIT_PATTERNS:$NEVER_COMMIT_PATTERNS"; do
    _name="${_p%%:*}"
    _pat="${_p#*:}"
    [ -n "$_pat" ] || continue
    valid_ere "$_pat" || {
      printf '%s' "BLOCKED: NIGHTSHIFT_$_name is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in your session settings."
      return 0
    }
  done

  if [ -n "$PROTECTED_DIRS" ] && ns_hardhat_is_git_write "$SCRUBBED"; then
    _verb=""
    ns_hardhat_git_verb "$SCRUBBED" add && _verb=add
    ns_hardhat_git_verb "$SCRUBBED" commit && _verb=commit
    if [ -n "$_verb" ]; then
      if printf '%s' "$SCRUBBED" | grep -qE -- '--git-dir|--work-tree'; then
        printf '%s' "BLOCKED: --git-dir/--work-tree point this $_verb somewhere the protected-directory guard cannot verify. Run it from inside the repository instead."
        return 0
      fi
      REPO="$(target_repo "$CMD" "${CWD:-$PROJECT_DIR}")"
      case "$?" in
        1) printf '%s' "BLOCKED: cannot tell which Git repository this $_verb targets, so the protected-directory guard cannot run. Run it from inside the repository."
           return 0 ;;
        2) REPO="$(repo_root "$PROJECT_DIR" "$CWD")" || REPO="$(ns_work_target "$PROJECT_DIR")" || {
             printf '%s' "BLOCKED: cannot tell which Git repository this $_verb targets, so the protected-directory guard cannot run. Run it from inside the repository."
             return 0
           } ;;
      esac
      _pathfile="$(mktemp "${TMPDIR:-/tmp}/ns-pd.XXXXXX")" || {
        printf '%s' "BLOCKED: cannot tell which paths this $_verb would write, so the protected-directory guard cannot run."
        return 0
      }
      ns_git_prospective_paths "$REPO" "$SCRUBBED" "$_verb" >"$_pathfile"
      _pathrc=$?
      if [ "$_pathrc" -eq 2 ]; then
        rm -f "$_pathfile"
        printf '%s' "BLOCKED: this $_verb uses a form the protected-directory guard cannot verify. Do not retry a rephrased form."
        return 0
      fi
      _hit=""
      while IFS= read -r -d '' _p; do
        [ -n "$_p" ] || continue
        if ns_path_under_protected "$_p" "$PROTECTED_DIRS"; then
          _hit="$_p"
          break
        fi
      done <"$_pathfile"
      rm -f "$_pathfile"
      if [ -n "$_hit" ]; then
        IFS=' |' read -ra _dirs <<<"$PROTECTED_DIRS"
        for d in "${_dirs[@]}"; do
          ns_path_under_protected "$_hit" "$d" && break
        done
        printf '%s' "BLOCKED: never git add/commit/tag/remote inside '$d' (a protected directory). Do not retry a rephrased form."
        return 0
      fi
    else
      IFS=' |' read -ra _dirs <<<"$PROTECTED_DIRS"
      read -ra _toks <<<"$SCRUBBED"
      for d in "${_dirs[@]}"; do
        [ -n "$d" ] || continue
        for _tok in "${_toks[@]}"; do
          case "$_tok" in
            "$d" | "$d"/* | */"$d" | */"$d"/* | *="$d" | *="$d"/*)
              printf '%s' "BLOCKED: never git add/commit/tag/remote inside '$d' (a protected directory). Do not retry a rephrased form."
              return 0
              ;;
          esac
        done
      done
    fi
  fi

  if ns_hardhat_is_commit "$SCRUBBED" && { [ -n "$EXPECTED_EMAIL" ] || [ -n "$NEVER_COMMIT_PATTERNS" ]; }; then
    if printf '%s' "$SCRUBBED" | grep -qE -- '--git-dir|--work-tree'; then
      printf '%s' "BLOCKED: --git-dir/--work-tree point this commit somewhere the configured commit guards cannot verify. Run the commit from inside the repository instead."
      return 0
    fi
    if [ -n "$EXPECTED_EMAIL" ] && printf '%s' "$SCRUBBED" |
      grep -qE -- '-c[[:space:]]*user\.email=|--author|GIT_(AUTHOR|COMMITTER)_EMAIL='; then
      printf '%s' "BLOCKED: this commit overrides the author identity on the command line, which the expected-identity guard cannot verify. Commit with the repository's configured identity."
      return 0
    fi
    REPO="$(target_repo "$CMD" "${CWD:-$PROJECT_DIR}")"
    case "$?" in
      1) printf '%s' "BLOCKED: cannot tell which Git repository this commit targets, so the configured commit guards cannot run. Run the commit from inside the repository."
         return 0 ;;
      2) REPO="$(repo_root "$PROJECT_DIR" "$CWD")" || REPO="$(ns_work_target "$PROJECT_DIR")" || {
           printf '%s' "BLOCKED: cannot tell which Git repository this commit targets, so the configured commit guards cannot run. Run the commit from inside the repository."
           return 0
         } ;;
    esac
    if [ -n "$EXPECTED_EMAIL" ]; then
      email="$(git -C "$REPO" config user.email 2>/dev/null || true)"
      if [ "$email" != "$EXPECTED_EMAIL" ]; then
        printf '%s' "BLOCKED: committer identity ('$email') is not the expected '$EXPECTED_EMAIL'. Fix git config user.email, then retry."
        return 0
      fi
    fi
    if [ -n "$NEVER_COMMIT_PATTERNS" ]; then
      _scope="the diff this commit would write"
      _diff="$(ns_git_prospective_diff "$REPO" "$SCRUBBED")"
      case "$?" in
        2) printf '%s' "BLOCKED: this commit uses a form the never-commit guard cannot verify. Do not retry a rephrased form."
           return 0 ;;
      esac
      if printf '%s' "$_diff" | grep -qiE "$NEVER_COMMIT_PATTERNS"; then
        printf '%s' "BLOCKED: $_scope matches a never-commit pattern. Remove it, restage, retry. Do not weaken the pattern list."
        return 0
      fi
    fi
  fi

  if [ -n "$FORBIDDEN_COMMANDS" ] && printf '%s' "$SCRUBBED" | grep -qE "$FORBIDDEN_COMMANDS"; then
    printf '%s' "BLOCKED: the command matches the owner's forbidden list for this shift. Find another way, or park the task with a note in $(ns_hardhat_state_name parking-lot) and keep working. Do not retry a rephrased form."
    return 0
  fi

  # forbiddenCommands is the owner's own list and stays independent of the categories: a command
  # can clear it and still need an allowance the shift does not hold.
  ns_hardhat_elevation_reason && return 0
  return 1
}

# Split a simple command into tokens. Rejects unmatched quotes. No eval.
ns_hardhat_split_tokens() { # <cmd> → fills __ns_hh_tok
  local tok rc=1 status
  __ns_hh_tok=()
  status="$(mktemp "${TMPDIR:-/tmp}/ns-hh.XXXXXX")" || {
    _ns_hardhat_split_tokens_chars "$1"
    return $?
  }
  while IFS= read -r -d '' tok; do
    __ns_hh_tok+=("$tok")
  done < <(_ns_hardhat_scan_feed "$1" split; echo $? >"$status")
  rc="$(cat "$status" 2>/dev/null || echo 1)"
  rm -f "$status"
  [ "$rc" -eq 0 ] && return 0
  _ns_hardhat_split_tokens_chars "$1"
}

_ns_hardhat_split_tokens_chars() { # <cmd> → fills __ns_hh_tok
  local s="$1" tok="" quote="" c
  __ns_hh_tok=()
  while [ -n "$s" ]; do
    c="${s%"${s#?}"}"
    s="${s#?}"
    if [ -n "$quote" ]; then
      if [ "$c" = "$quote" ]; then
        quote=""
      else
        tok="${tok}${c}"
      fi
      continue
    fi
    case "$c" in
      \' | \") quote="$c" ;;
      [[:space:]])
        if [ -n "$tok" ]; then
          __ns_hh_tok+=("$tok")
          tok=""
        fi
        ;;
      *) tok="${tok}${c}" ;;
    esac
  done
  [ -z "$quote" ] || return 1
  [ -n "$tok" ] && __ns_hh_tok+=("$tok")
  return 0
}

ns_hardhat_canon_regular_file() { # <path>
  local p="$1" dir
  [ -n "$p" ] || return 1
  [ -f "$p" ] && [ ! -L "$p" ] || return 1
  case "$p" in
    */*) dir="$(cd -P "${p%/*}" >/dev/null 2>&1 && pwd -P)" || return 1 ;;
    *) return 1 ;;
  esac
  printf '%s/%s' "$dir" "${p##*/}"
}

# True when the command is exactly a plugin Stop/Reset/Purge helper for this workspace.
# Invoked after lease targeting and before unbound, so a fenced conversation can recover.
ns_hardhat_trusted_shift_control() { # <cmd> <plugin_root> <workspace>
  local cmd="$1" plugin="$2" workspace="$3"
  local script project="" confirm="" i tok helper expected resolved
  [ -n "$cmd" ] && [ -n "$plugin" ] && [ -n "$workspace" ] || return 1
  case "$cmd" in
    *$'\n'* | *$'\r'*) return 1 ;;
  esac
  printf '%s' "$cmd" | grep -qE '[;&|`$<>]' && return 1
  printf '%s' "$cmd" | grep -q '\$' && return 1
  ns_hardhat_split_tokens "$cmd" || return 1
  [ "${#__ns_hh_tok[@]}" -ge 3 ] || return 1
  i=0
  case "${__ns_hh_tok[0]}" in
    bash | sh | /bin/bash | /usr/bin/bash)
      i=1
      ;;
  esac
  script="${__ns_hh_tok[$i]}"
  script="$(ns_hardhat_canon_regular_file "$script")" || return 1
  plugin="$(cd -P "$plugin" >/dev/null 2>&1 && pwd -P)" || return 1
  expected=""
  for helper in stop-shift.sh reset-shift.sh purge-workspace.sh; do
    tok="$(ns_hardhat_canon_regular_file "$plugin/runtime/$helper")" || continue
    if [ "$script" = "$tok" ]; then
      expected="$helper"
      break
    fi
  done
  [ -n "$expected" ] || return 1
  i=$((i + 1))
  while [ "$i" -lt "${#__ns_hh_tok[@]}" ]; do
    tok="${__ns_hh_tok[$i]}"
    i=$((i + 1))
    case "$tok" in
      --project)
        [ "$i" -lt "${#__ns_hh_tok[@]}" ] || return 1
        project="${__ns_hh_tok[$i]}"
        i=$((i + 1))
        ;;
      --reason)
        [ "$i" -lt "${#__ns_hh_tok[@]}" ] || return 1
        i=$((i + 1))
        ;;
      --confirm-path)
        [ "$i" -lt "${#__ns_hh_tok[@]}" ] || return 1
        confirm="${__ns_hh_tok[$i]}"
        i=$((i + 1))
        ;;
      *) return 1 ;;
    esac
  done
  [ -n "$project" ] || return 1
  case "$project" in /*) ;; *) return 1 ;; esac
  resolved="$(cd -P "$project" 2>/dev/null && pwd)" || return 1
  if [ -e "$resolved/.nightshift-link" ] || [ -L "$resolved/.nightshift-link" ]; then
    resolved="$(ns_workspace_root "$resolved" 2>/dev/null)" || return 1
  fi
  workspace="$(cd -P "$workspace" 2>/dev/null && pwd)" || return 1
  [ "$resolved" = "$workspace" ] || return 1
  if [ "$expected" = purge-workspace.sh ]; then
    [ -n "$confirm" ] || return 1
  fi
  return 0
}

# Restricted modes. A spent hard budget (`wrapup`) narrows the shift to wrap-up: reading, committing
# the work in progress, and writing the receipt, the punch list and the inbox. Reading stays free;
# a tool this guard cannot classify is denied, so a new tool never widens wrap-up. The plan room
# (`plan`) uses only the places its edit tools may write; ns_hardhat_plan_room_denial holds the rest.
# Shell commands are matched by their text, as every hardhat rule is: hardening, not a sandbox.

# ns_hardhat_readonly_tool <tool> — a tool that only reads.
ns_hardhat_readonly_tool() {
  case "$1" in
    Read | Grep | Glob | LS | NotebookRead | TodoWrite | WebFetch | WebSearch | ToolSearch | Skill) return 0 ;;
  esac
  return 1
}

# ns_hardhat_file_write_tool <tool> — a tool whose payload names the files it writes.
ns_hardhat_file_write_tool() {
  ns_list_has "$1" "${NS_HOST_WRITE_TOOLS:-}"
}

# ns_hardhat_restricted_places <mode> — the canonical paths a restricted mode may write, one per
# line: a folder admits everything under it.
ns_hardhat_restricted_places() {
  local key p
  case "$1" in
    wrapup) set -- receipts punch-list parking-lot parked snag-log ;;
    plan)
      # The place the plan goes, the room's own notebook beside it, and the owner's review decisions:
      # the answer to a parked decision and the disposition of a snag.
      p="$(ns_plan_room_place "$NS")" || return 1
      ns_hardhat_canon_write_target "$p" || printf '%s' "$p"
      printf '\n'
      set -- plan-record parking-lot parked snag-log
      ;;
    *) return 1 ;;
  esac
  for key in "$@"; do
    p="$(ns_layout_path "$NS" "$key")" || continue
    ns_hardhat_canon_write_target "$p" || printf '%s' "$p"
    printf '\n'
  done
}

# ns_hardhat_outside_places <target> — status 0 when a write target falls outside every place in
# NS_HARDHAT_PLACES. An unresolvable target is outside.
ns_hardhat_outside_places() {
  local t="$1" place
  # An apply_patch target arrives as its header line.
  t="${t#\*\*\* Add File: }"
  t="${t#\*\*\* Update File: }"
  t="${t#\*\*\* Delete File: }"
  t="${t#\*\*\* Move to: }"
  t="$(ns_hardhat_canon_write_target "$t")" || return 0
  [ ! -L "$t" ] || return 0
  while IFS= read -r place; do
    [ -n "$place" ] || continue
    case "$t" in "$place" | "$place"/*) return 1 ;; esac
  done <<<"$NS_HARDHAT_PLACES"
  return 0
}

# ns_hardhat_command_allowed <scrubbed-command> <mode> — status 0 for a command that only reads, or,
# in wrapup, that also stages and commits. Any redirection that writes, command substitution,
# background job or unlisted program denies the whole command.
ns_hardhat_command_allowed() {
  local cmd="$1" mode="$2" seg word verb rest
  case "$cmd" in *"\$("* | *"\`"* | *"<("* | *">("*) return 1 ;; esac
  cmd="$(printf '%s' "$cmd" | sed -E 's#[0-9]*>&[0-9]+##g; s#&?[0-9]*>{1,2}[[:space:]]*/dev/null##g')"
  case "$cmd" in *'>'*) return 1 ;; esac
  while IFS= read -r seg; do
    seg="$(printf '%s' "$seg" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//')"
    [ -n "$seg" ] || continue
    while [[ $seg =~ ^[A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*[[:space:]]+ ]]; do
      seg="${seg:${#BASH_REMATCH[0]}}"
    done
    # The program, honouring quotes: every skill writes the dispatcher as "<plugin-root>/runtime/ns".
    case "$seg" in
      \"* | \'*)
        word="${seg:1}"
        word="${word%%"${seg:0:1}"*}"
        rest="${seg:$((${#word} + 2))}"
        ;;
      *)
        word="${seg%%[[:space:]]*}"
        rest=""
        [ "$word" = "$seg" ] || rest="${seg#*[[:space:]]}"
        ;;
    esac
    rest="${rest#"${rest%%[![:space:]]*}"}"
    case "${word##*/}" in
      cat | head | tail | wc | grep | egrep | fgrep | ag | ls | tree | file | stat | du | df | \
        pwd | cd | echo | printf | true | false | test | '[' | which | type | basename | \
        dirname | realpath | readlink | cut | tr | nl | column | diff | cmp | comm | jq)
        ;;
      sort)
        case " $rest " in *' -o'* | *' --output'*) return 1 ;; esac
        ;;
      rg)
        case "$rest" in *'--pre'* | *'--hostname-bin'*) return 1 ;; esac
        ;;
      date)
        case " $rest " in *' -s'* | *' --set'*) return 1 ;; esac
        ;;
      find)
        # -exec covers -execdir, -ok covers -okdir and -fprint covers -fprintf.
        case " $rest " in *' -delete'* | *' -exec'* | *' -ok'* | *' -fprint'* | *' -fls'*) return 1 ;; esac
        ;;
      git)
        verb="$(ns_hardhat_git_subcommand "$rest")"
        case "$verb" in
          status | diff | log | show | rev-parse | ls-files | grep | blame | describe)
            case " $rest " in
              *'--output'* | *'--ext-diff'* | *'--textconv'* | *'--no-index'* | *'--exec-path'* | *'--config-env'* | *' -c '*) return 1 ;;
            esac
            ;;
          add | commit) [ "$mode" = wrapup ] || return 1 ;;
          *) return 1 ;;
        esac
        ;;
      ns)
        case "$word" in */runtime/ns | ns) ;; *) return 1 ;; esac
        case "${rest%%[[:space:]]*}" in
          bind | path | punch-list | status | doctor | help) ;;
          *) return 1 ;;
        esac
        ;;
      *) return 1 ;;
    esac
  done < <(printf '%s\n' "$cmd" | sed -E 's/(\|\||&&|[;|&])/\n/g')
  return 0
}

# ns_hardhat_restricted_allows <tool> <payload> <scrubbed-command> <mode> — status 0 when a restricted
# mode lets this call through.
ns_hardhat_restricted_allows() {
  local tool="$1" payload="$2" cmd="$3" mode="$4" rc
  ns_hardhat_readonly_tool "$tool" && return 0
  if ns_hardhat_is_command_tool "$tool"; then
    ns_hardhat_command_allowed "$cmd" "$mode"
    return
  fi
  ns_hardhat_file_write_tool "$tool" || return 1
  NS_HARDHAT_PLACES="$(ns_hardhat_restricted_places "$mode")" || return 1
  ns_hardhat_payload_targets "$tool" "$payload" "$cmd" ns_hardhat_outside_places
  rc=$?
  [ "$rc" -eq 1 ]
}

# ns_hardhat_git_subcommand <arguments-after-git> — the subcommand, past global options such as
# `-C <dir>` and `-c <key=value>`.
ns_hardhat_git_subcommand() {
  local skip=0 arg
  for arg in $1; do
    if [ "$skip" -eq 1 ]; then
      skip=0
      continue
    fi
    case "$arg" in
      -C | -c | --git-dir | --work-tree | --namespace) skip=1 ;;
      -*) ;;
      *) printf '%s' "$arg"; return 0 ;;
    esac
  done
  return 1
}

# ns_hardhat_plan_probe <tool> <command> — the call that binds an unbound plan room to this
# conversation, as the binding probe binds a shift.
ns_hardhat_plan_probe() {
  ns_hardhat_is_command_tool "$1" || return 1
  [ "$2" = ": nightshift-plan-probe" ] || [ "$2" = "\$null = 'nightshift-plan-probe'" ]
}

# ns_hardhat_plan_room_targeted <target> — a path or command that reaches the plan room marker: its
# name as a path component, a glob across the folder that holds it, or the plan-exit verb that
# removes it.
ns_hardhat_plan_room_targeted() {
  local normalized run_rel candidate canon root
  normalized="$(printf '%s' "$1" | sed "s#\\\\/#/#g; s#[\"']##g")"
  printf '%s' "$normalized" | grep -qE '(^|[/[:space:]])\.?plan-room($|[^[:alnum:]_.-])' && return 0
  printf '%s' "$normalized" | grep -qE '(^|[^[:alnum:]_-])plan-exit(\.sh|\.ps1)?($|[^[:alnum:]_./-])' && return 0
  if ns_hardhat_control_delete_verb "$normalized"; then
    root="$(ns_hardhat_canon_write_target "$NS")"
    while IFS= read -r candidate; do
      canon="$(ns_hardhat_canon_write_target "$candidate")" || continue
      if [ "$canon" = "$root" ] || ns_hardhat_control_dir_hit "$canon"; then return 0; fi
    done < <(ns_hardhat_control_candidates "$normalized")
  fi
  ns_hardhat_nightshift_dir_context "$normalized" || return 1
  case "$normalized" in
    *'plan-*'* | *'plan-?'* | *'plan-['* | *'plan-{'* | *'.nightshift/*'* | *'.nightshift/.*'*) return 0 ;;
  esac
  if ns_hardhat_control_dir_rel run_rel; then
    case "$normalized" in *"$run_rel/"'*'* | *"$run_rel/"'?'*) return 0 ;; esac
  fi
  return 1
}

# ns_hardhat_payload_targets_plan_room <tool> <payload> <command> — any call that reaches the marker.
# A payload this guard cannot read is treated as reaching it, as the lease guard does.
ns_hardhat_payload_targets_plan_room() {
  local rc
  ns_hardhat_payload_targets "$1" "$2" "$3" ns_hardhat_plan_room_targeted
  rc=$?
  [ "$rc" -eq 0 ] && return 0
  [ "$rc" -eq 2 ] || return 1
  ! ns_list_has "$1" "${NS_HOST_QUESTION_TOOLS:-}" || return 1
  case "$1" in
    WebFetch | WebSearch | Task | TodoWrite) return 1 ;;
    *) return 0 ;;
  esac
}

# ns_hardhat_plan_room_reason <tool> <payload> <scrubbed-command> <raw-command> <session> <host> —
# the plan room's answer to this call: status 0 with a denial to print, 1 to let it through, 3 when
# this call was the probe that bound the room.
ns_hardhat_plan_room_reason() {
  ns_plan_room_open "$NS" || return 1
  if ns_hardhat_plan_probe "$1" "$4"; then
    if [ -n "$5" ] && [ -z "$(ns_plan_room_line "$NS" 1)" ] && ns_hardhat_active \
      && [ "$5" = "$(ns_session_line "$NS" 1)" ]; then
      ns_plan_room_withdraw "$NS" "$5"
      ns_plan_room_on_shift_message
      return 0
    fi
    if ns_plan_room_bind "$NS" "$5" "$6"; then
      return 3
    fi
    printf 'BLOCKED: the plan room is bound to another conversation. Open that conversation to plan, or the owner leaves the plan room with /nightshift:plan-exit.'
    return 0
  fi
  if ns_hardhat_payload_targets_plan_room "$1" "$2" "$3"; then
    ns_plan_room_marker_message
    return 0
  fi
  ns_plan_room_binds "$NS" "$5" || return 1
  ns_hardhat_plan_room_denial "$1" "$2" "$3"
}

# ns_hardhat_plan_room_denial <tool> <payload> <scrubbed-command> — what the bound plan room refuses:
# status 0 with the denial to print, 1 to let the call through. The room reminds the planning
# conversation on every owner message, so it refuses only an edit tool writing outside the plan's
# places, a command writing the rules file that holds the room's lists, and a call on the owner's
# planRoom lists. Every other tool runs, a tool no host had yet when this was written included.
ns_hardhat_plan_room_denial() {
  local tool="$1" payload="$2" cmd="$3" rc entry
  if ns_hardhat_file_write_tool "$tool"; then
    NS_HARDHAT_PLACES="$(ns_hardhat_restricted_places plan)" || {
      ns_plan_room_message "$NS"
      return 0
    }
    ns_hardhat_payload_targets "$tool" "$payload" "$cmd" ns_hardhat_outside_places
    rc=$?
    [ "$rc" -eq 1 ] && return 1
    ns_plan_room_message "$NS"
    return 0
  fi
  if ns_hardhat_is_command_tool "$tool"; then
    if ns_hardhat_rules_targeted "$cmd"; then
      ns_plan_room_rules_message "$NS"
      return 0
    fi
    entry="$(ns_plan_room_blocked_command "$NS" "$cmd")"
    rc=$?
    case "$rc" in
      0) ns_plan_room_block_message "$NS" blockedCommands "$entry"; return 0 ;;
      2) printf 'BLOCKED: the plan room cannot read its command list: %s. Fix %s or run Setup again.' "$entry" "$(ns_layout_name "$NS" rules)"; return 0 ;;
    esac
    return 1
  fi
  entry="$(ns_plan_room_blocked_tool "$NS" "$tool")"
  rc=$?
  case "$rc" in
    0) ns_plan_room_block_message "$NS" blockedTools "$entry"; return 0 ;;
    2) printf 'BLOCKED: the plan room cannot read its tool list: %s. Fix %s or run Setup again.' "$entry" "$(ns_layout_name "$NS" rules)"; return 0 ;;
  esac
  return 1
}
