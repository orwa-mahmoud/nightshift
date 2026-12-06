#!/usr/bin/env bash
# projects.sh — the person's Nightshift projects, one absolute path per line.
#
# The file is $XDG_CONFIG_HOME/nightshift/projects.md, or ~/.config/nightshift/projects.md when
# that is unset. On Windows (Git Bash) it is %APPDATA%\nightshift\projects.md, the same file the
# PowerShell runtime writes. Blank lines and comments are kept. A path listed twice is one
# project, in the order first seen. A path whose folder is gone stays in the file.
#
# Setup and a shift record their workspace through ns_projects_remember. A workspace under the
# system temporary directory is recorded only when the list file itself is under that directory,
# so a fixture run never writes the developer's own list. ns projects add records any folder.

# ns_projects_file_for <uname> — the list file for that operating system. Status 1 when the
# per-user folder cannot be named.
ns_projects_file_for() {
  local os="$1" base
  case "$os" in
    MINGW* | MSYS* | CYGWIN*)
      base="${APPDATA:-}"
      [ -n "$base" ] || return 1
      base="${base%\\}"
      base="${base%/}"
      printf '%s\\nightshift\\projects.md' "$base"
      ;;
    *)
      base="${XDG_CONFIG_HOME:-}"
      if [ -z "$base" ]; then
        [ -n "${HOME:-}" ] || return 1
        base="$HOME/.config"
      fi
      base="${base%/}"
      printf '%s/nightshift/projects.md' "$base"
      ;;
  esac
}

# ns_projects_file — the list file on this machine.
ns_projects_file() {
  ns_projects_file_for "$(uname -s)"
}

# ns_projects_strip <path> — drop a trailing slash, leaving a filesystem root alone.
ns_projects_strip() {
  local p="$1"
  while :; do
    case "$p" in
      /) break ;;
      */) p="${p%/}" ;;
      *\\)
        case "$p" in
          [A-Za-z]:\\) break ;;
          *) p="${p%\\}" ;;
        esac
        ;;
      *) break ;;
    esac
  done
  printf '%s' "$p"
}

# ns_projects_absolute <path> — true for a POSIX absolute path or a Windows drive path.
ns_projects_absolute() {
  case "$1" in
    /* | [A-Za-z]:[/\\]*) return 0 ;;
  esac
  return 1
}

# ns_projects_has_prefix <path> <root> — true when path is the root or a file inside it.
ns_projects_has_prefix() {
  local path="$1" root="$2"
  root="$(ns_projects_strip "$root")"
  [ -n "$root" ] || return 1
  [ "$path" = "$root" ] && return 0
  [ "${path#"$root"/}" != "$path" ]
}

# ns_projects_under_temp <path> — true when the path is inside the system temporary directory.
ns_projects_under_temp() {
  local path="$1" canon root
  [ -n "$path" ] || return 1
  if [ -d "$path" ]; then
    canon="$(cd -P -- "$path" 2>/dev/null && pwd)" || canon="$path"
  else
    canon="$path"
  fi
  canon="$(ns_projects_strip "$canon")"
  path="$(ns_projects_strip "$path")"
  if [ -n "${TMPDIR:-}" ]; then
    if [ -d "$TMPDIR" ]; then
      root="$(cd -P -- "$TMPDIR" 2>/dev/null && pwd)" || root="$TMPDIR"
    else
      root="$TMPDIR"
    fi
    ns_projects_has_prefix "$canon" "$root" && return 0
    ns_projects_has_prefix "$path" "$root" && return 0
  fi
  for root in /tmp /private/tmp /var/folders /private/var/folders; do
    ns_projects_has_prefix "$canon" "$root" && return 0
    ns_projects_has_prefix "$path" "$root" && return 0
  done
  return 1
}

# ns_projects_auto <workspace> <file> — status 0 when setup or a shift should record the workspace.
ns_projects_auto() {
  if ns_projects_under_temp "$1"; then
    ns_projects_under_temp "${2%/*}" || return 1
  fi
  return 0
}

# ns_projects_canon <path> — an absolute path. An existing directory is the physical path.
ns_projects_canon() {
  local p="$1" base
  case "$p" in
    *$'\n'* | *$'\r'* | *$'\t'*) return 1 ;;
    '') return 1 ;;
  esac
  case "$p" in
    /* | [A-Za-z]:[/\\]*) ;;
    *)
      base="$(pwd -P)" || return 1
      p="$base/$p"
      ;;
  esac
  if [ -d "$p" ]; then
    (cd -P -- "$p" && pwd) || return 1
    return 0
  fi
  ns_projects_strip "$p"
}

# ns_projects_store <canonical> — the spelling written into the file.
ns_projects_store() {
  local p os
  p="$(ns_projects_strip "$1")"
  os="$(uname -s)"
  case "$os" in
    MINGW* | MSYS* | CYGWIN*)
      if declare -F ns_native_display_path >/dev/null 2>&1; then
        ns_native_display_path "$p"
        return 0
      fi
      ;;
  esac
  printf '%s' "$p"
}

# ns_projects_key <path> — the comparison form. macOS and Windows fold case; separators match.
ns_projects_key() {
  local p="$1" os
  p="${p//\\//}"
  p="$(ns_projects_strip "$p")"
  os="$(uname -s)"
  case "$os" in
    Darwin | MINGW* | MSYS* | CYGWIN*)
      printf '%s' "$p" | tr '[:upper:]' '[:lower:]'
      ;;
    *)
      printf '%s' "$p"
      ;;
  esac
}

# ns_projects_match <path> — the key of a path, following a directory that is still there.
ns_projects_match() {
  local p="$1" c
  if [ -d "$p" ]; then
    c="$(cd -P -- "$p" 2>/dev/null && pwd)" || c="$p"
    p="$c"
  fi
  ns_projects_key "$p"
}

# ns_projects_same <a> <b> — true when both name one project.
ns_projects_same() {
  local a b
  a="$(ns_projects_match "$1")"
  b="$(ns_projects_match "$2")"
  [ -n "$a" ] && [ "$a" = "$b" ]
}

# ns_projects_line_path <line> — the absolute path a line holds, or status 1 for a note.
ns_projects_line_path() {
  local line="$1"
  line="${line#"${line%%[![:space:]]*}"}"
  line="${line%"${line##*[![:space:]]}"}"
  line="${line%$'\r'}"
  case "$line" in
    '' | \#*) return 1 ;;
    *$'\n'* | *$'\r'* | *$'\t'*) return 1 ;;
  esac
  ns_projects_absolute "$line" || return 1
  printf '%s' "$(ns_projects_strip "$line")"
}

# ns_projects_write <file> [line...] — replace the file, or remove it when nothing remains.
ns_projects_write() {
  local file="$1" tmp
  shift
  tmp="$file.tmp.$$"
  if [ -L "$file" ]; then
    printf 'projects: %s is a symlink\n' "$file" >&2
    return 2
  fi
  if [ "$#" -eq 0 ]; then
    rm -f -- "$file" "$tmp"
    return 0
  fi
  if ! printf '%s\n' "$@" >"$tmp"; then
    rm -f -- "$tmp"
    return 1
  fi
  if ! mv -f -- "$tmp" "$file"; then
    rm -f -- "$tmp"
    return 1
  fi
  return 0
}

# ns_projects_mutate add|remove <path> — rewrite the list. Prints the result on stdout unless
# NS_PROJECTS_QUIET=1. Status 2 when add is not a folder, remove names nothing, or the write fails.
ns_projects_mutate() {
  local op="$1" raw="$2" file canon stored target line path found=0 result_path
  local lock held=0 dir key dup k
  local -a keep seen
  case "$op" in
    add | remove) ;;
    *) return 1 ;;
  esac
  canon="$(ns_projects_canon "$raw")" || {
    printf 'projects: not a folder: %s\n' "$raw" >&2
    return 2
  }
  if [ "$op" = add ] && [ ! -d "$canon" ]; then
    printf 'projects: not a folder: %s\n' "$raw" >&2
    return 2
  fi
  stored="$(ns_projects_store "$canon")"
  target="$stored"
  file="$(ns_projects_file)" || {
    printf 'projects: no per-user folder for the project list\n' >&2
    return 2
  }
  if [ -L "$file" ]; then
    printf 'projects: %s is a symlink\n' "$file" >&2
    return 2
  fi
  if [ -e "$file" ] && [ ! -f "$file" ]; then
    printf 'projects: %s is not a file\n' "$file" >&2
    return 2
  fi
  dir="${file%/*}"
  mkdir -p -- "$dir" || {
    printf 'projects: cannot create %s\n' "$dir" >&2
    return 2
  }
  lock="$dir/.projects.md.lock.d"
  held=0
  if declare -F ns_pid_lock >/dev/null 2>&1 && ns_pid_lock "$lock"; then
    held=1
  fi
  keep=()
  seen=()
  found=0
  result_path="$stored"
  if [ -f "$file" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
      line="${line%$'\r'}"
      path=""
      path="$(ns_projects_line_path "$line" 2>/dev/null)" || path=""
      if [ -n "$path" ]; then
        key="$(ns_projects_match "$path")"
        dup=0
        if [ "${#seen[@]}" -gt 0 ]; then
          for k in "${seen[@]}"; do
            [ "$k" = "$key" ] || continue
            dup=1
            break
          done
        fi
        if ns_projects_same "$path" "$target"; then
          found=1
          if [ "$op" = remove ] || [ "$dup" -eq 1 ]; then
            continue
          fi
          result_path="$path"
          keep[${#keep[@]}]="$line"
          seen[${#seen[@]}]="$key"
          continue
        fi
        if [ "$dup" -eq 1 ]; then
          continue
        fi
        seen[${#seen[@]}]="$key"
      fi
      keep[${#keep[@]}]="$line"
    done <"$file"
  fi
  if [ "$op" = add ] && [ "$found" -eq 0 ]; then
    keep[${#keep[@]}]="$stored"
    result_path="$stored"
  fi
  if [ "$op" = remove ] && [ "$found" -eq 0 ]; then
    [ "$held" -eq 0 ] || ns_pid_unlock "$lock"
    printf 'projects: not listed: %s\n' "$raw" >&2
    return 2
  fi
  if [ "${#keep[@]}" -eq 0 ]; then
    ns_projects_write "$file" || {
      [ "$held" -eq 0 ] || ns_pid_unlock "$lock"
      printf 'projects: cannot write %s\n' "$file" >&2
      return 2
    }
  else
    ns_projects_write "$file" "${keep[@]}" || {
      [ "$held" -eq 0 ] || ns_pid_unlock "$lock"
      printf 'projects: cannot write %s\n' "$file" >&2
      return 2
    }
  fi
  [ "$held" -eq 0 ] || ns_pid_unlock "$lock"
  if [ "${NS_PROJECTS_QUIET:-0}" != 1 ]; then
    if [ "$op" = add ]; then
      if [ "$found" -eq 1 ]; then
        printf 'already\t%s\n' "$result_path"
      else
        printf 'added\t%s\n' "$result_path"
      fi
    else
      printf 'removed\t%s\n' "$result_path"
    fi
  fi
  return 0
}

# ns_projects_add [--quiet] <dir> — record one folder. A second time changes nothing.
ns_projects_add() {
  if [ "${1:-}" = --quiet ]; then
    shift
    NS_PROJECTS_QUIET=1 ns_projects_mutate add "$1"
    return $?
  fi
  ns_projects_mutate add "$1"
}

# ns_projects_remove <dir> — drop one folder. A missing folder is still removed.
ns_projects_remove() {
  ns_projects_mutate remove "$1"
}

# ns_projects_remember <dir> — setup and a shift. Quiet, and never fails the caller.
ns_projects_remember() {
  local file
  [ -n "${1:-}" ] && [ -d "$1" ] || return 0
  file="$(ns_projects_file 2>/dev/null)" || return 0
  ns_projects_auto "$1" "$file" || return 0
  ns_projects_add --quiet "$1" || printf 'projects: could not record %s\n' "$1" >&2
  return 0
}

# ns_projects_list — one path per line. A folder that is gone gets a tab and the word missing.
ns_projects_list() {
  local file line path key dup k
  local -a seen
  file="$(ns_projects_file)" || {
    printf 'projects: no per-user folder for the project list\n' >&2
    return 2
  }
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  seen=()
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    path="$(ns_projects_line_path "$line" 2>/dev/null)" || continue
    key="$(ns_projects_match "$path")"
    dup=0
    if [ "${#seen[@]}" -gt 0 ]; then
      for k in "${seen[@]}"; do
        [ "$k" = "$key" ] || continue
        dup=1
        break
      done
    fi
    [ "$dup" -eq 0 ] || continue
    seen[${#seen[@]}]="$key"
    if [ -d "$path" ]; then
      printf '%s\n' "$path"
    else
      printf '%s\tmissing\n' "$path"
    fi
  done <"$file"
  return 0
}

# ---------------------------------------------------------------------------------------------
# Projects the person already works in
#
# The agents record the folders they run in. Claude Code keeps one folder of session files per
# project, each line carrying the session's cwd. Codex opens each session file with the folder the
# session ran in. Cursor keeps a workspace.json for every folder it opened. Those records are read,
# never the disk: a folder they name is a Nightshift project when it, or a folder above it short
# of the home folder, holds .nightshift/ or a .nightshift-link to one. A folder inside .nightshift/
# is Nightshift's own worker in a worktree or run folder, never where the person works, so it
# names no project.

# ns_projects_unjson — a JSON string body on stdin, with \\, \/ and \" undone.
ns_projects_unjson() {
  sed 's/\\\//\//g; s/\\"/"/g; s/\\\\/\\/g'
}

# ns_projects_claude_folders — each Claude Code project's cwd, from its newest session that names one.
ns_projects_claude_folders() {
  local root dir file cwd
  local -a when
  root="${CLAUDE_CONFIG_DIR:-${HOME:-}/.claude}/projects"
  [ -d "$root" ] || return 0
  # Modification time, a tab, then the path: one stat call for each project's sessions.
  case "$(uname -s)" in
    Darwin | *BSD) when=(-f '%m%t%N') ;;
    *) when=(-c $'%Y\t%n') ;;
  esac
  for dir in "$root"/*/; do
    [ -d "$dir" ] || continue
    while IFS=$'\t' read -r _ file; do
      [ -f "$file" ] || continue
      cwd="$(grep -m 1 -o '"cwd":"[^"]*"' "$file" 2>/dev/null)" || continue
      cwd="${cwd#\"cwd\":\"}"
      printf '%s\n' "${cwd%\"}" | ns_projects_unjson
      break
    done < <(stat "${when[@]}" "$dir"*.jsonl 2>/dev/null | sort -rn | head -n 3)
  done
}

# ns_projects_codex_folders — the folder each Codex session ran in, from its first line.
ns_projects_codex_folders() {
  local root dir
  root="${CODEX_HOME:-${HOME:-}/.codex}"
  for dir in "$root/sessions" "$root/archived_sessions"; do
    [ -d "$dir" ] || continue
    find "$dir" -type f -name 'rollout-*.jsonl' -print0 2>/dev/null |
      xargs -0 awk 'FNR == 1 { print; nextfile }' 2>/dev/null |
      grep -o '"cwd":"[^"]*"' | sed 's/^"cwd":"//; s/"$//' | ns_projects_unjson
  done
}

# ns_projects_cursor_storage_for <uname> — Cursor's workspace storage folder on that system.
ns_projects_cursor_storage_for() {
  case "$1" in
    Darwin) printf '%s/Library/Application Support/Cursor/User/workspaceStorage' "${HOME:-}" ;;
    MINGW* | MSYS* | CYGWIN*)
      [ -n "${APPDATA:-}" ] || return 1
      printf '%s/Cursor/User/workspaceStorage' "${APPDATA%\\}"
      ;;
    *) printf '%s/Cursor/User/workspaceStorage' "${XDG_CONFIG_HOME:-${HOME:-}/.config}" ;;
  esac
}

# ns_projects_cursor_folders — every local folder Cursor opened. A Windows drive comes back as C:/...
ns_projects_cursor_folders() {
  local root file url path
  root="$(ns_projects_cursor_storage_for "$(uname -s)")" || return 0
  [ -d "$root" ] || return 0
  for file in "$root"/*/workspace.json; do
    [ -f "$file" ] || continue
    url="$(grep -m 1 -o '"folder"[[:space:]]*:[[:space:]]*"file://[^"]*"' "$file" 2>/dev/null)" || continue
    url="${url#*\"file://}"
    url="${url%\"}"
    path="$(printf '%b' "${url//%/\\x}")"
    case "$path" in /[A-Za-z]:/*) path="${path#/}" ;; esac
    printf '%s\n' "$path"
  done
}

# ns_projects_workspace_of <folder> — the Nightshift workspace that folder belongs to. Status 1
# when there is none below the home folder, or when the folder is inside .nightshift/.
ns_projects_workspace_of() {
  local d="${1//\\//}" parent
  case "$d" in
    */.nightshift/* | */.nightshift) return 1 ;;
  esac
  d="$(ns_projects_strip "$d")"
  while [ -n "$d" ] && [ "$d" != "${HOME:-}" ]; do
    if [ -f "$d/.nightshift-link" ] && [ ! -L "$d/.nightshift-link" ]; then
      ns_workspace_root "$d"
      return
    fi
    if [ -d "$d/.nightshift" ] && [ ! -L "$d/.nightshift" ]; then
      printf '%s' "$d"
      return 0
    fi
    parent="${d%/*}"
    case "$parent" in '' | [A-Za-z]:) return 1 ;; esac
    [ "$parent" != "$d" ] || return 1
    d="$parent"
  done
  return 1
}

# ns_projects_found — the Nightshift projects the agents worked in that the list does not hold yet,
# one canonical path per line. A temporary folder is left out unless the list itself is temporary.
ns_projects_found() {
  local file folder ws canon key k dup
  local -a seen
  file="$(ns_projects_file)" || {
    printf 'projects: no per-user folder for the project list\n' >&2
    return 2
  }
  seen=()
  while IFS= read -r folder; do
    folder="${folder%$'\t'missing}"
    [ -n "$folder" ] || continue
    seen[${#seen[@]}]="$(ns_projects_match "$folder")"
  done < <(ns_projects_list)
  while IFS= read -r folder; do
    [ -n "$folder" ] || continue
    ws="$(ns_projects_workspace_of "$folder" 2>/dev/null)" || continue
    canon="$(ns_projects_canon "$ws")" || continue
    [ -d "$canon" ] || continue
    ns_projects_auto "$canon" "$file" || continue
    key="$(ns_projects_match "$canon")"
    dup=0
    if [ "${#seen[@]}" -gt 0 ]; then
      for k in "${seen[@]}"; do
        [ "$k" = "$key" ] || continue
        dup=1
        break
      done
    fi
    [ "$dup" -eq 0 ] || continue
    seen[${#seen[@]}]="$key"
    printf '%s\n' "$(ns_projects_store "$canon")"
  done < <({ ns_projects_claude_folders; ns_projects_codex_folders; ns_projects_cursor_folders; } 2>/dev/null | LC_ALL=C sort -u)
  return 0
}

# ns_projects_import — add every project ns_projects_found names; prints added and the path for each.
ns_projects_import() {
  local folder rc=0
  while IFS= read -r folder; do
    [ -n "$folder" ] || continue
    ns_projects_add "$folder" || rc=2
  done < <(ns_projects_found)
  return "$rc"
}
