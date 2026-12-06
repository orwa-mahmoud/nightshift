#!/usr/bin/env bash
# schedule-records.sh — Markdown records for schedules and for each of their runs.
#
# Sourced by schedule.sh once a record verb is on the command line. add, list, show,
# change, pause, resume and remove write and read those records. They start nothing
# and register nothing. A project schedule lives in the project's .nightshift/schedules/.
# A person-wide schedule lives in the per-user Nightshift folder, under schedules/.
# Each run is its own file under schedules/runs/<schedule-id>/.
#
# The caller has already sourced lib.sh.

ns_sched_die() {
  printf 'schedule: %s\n' "$1" >&2
  exit 1
}

ns_sched_mark() { NS_SCHED_SEEN="${NS_SCHED_SEEN}$1,"; }

ns_sched_seen() {
  case "$NS_SCHED_SEEN" in
    *,"$1",*) return 0 ;;
    *) return 1 ;;
  esac
}

ns_sched_trim() {
  local s="${1-}"
  s="${s#"${s%%[![:space:]]*}"}"
  s="${s%"${s##*[![:space:]]}"}"
  printf '%s' "$s"
}

ns_sched_date_ok() {
  awk -v d="$1" 'BEGIN {
    if (d !~ /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/) exit 1
    split(d, p, "-")
    y = p[1] + 0
    m = p[2] + 0
    day = p[3] + 0
    if (m < 1 || m > 12 || day < 1) exit 1
    split("31 29 31 30 31 30 31 31 30 31 30 31", dim, " ")
    max = dim[m] + 0
    if (m == 2 && (y % 4 != 0 || (y % 100 == 0 && y % 400 != 0))) max = 28
    if (day > max) exit 1
    exit 0
  }'
}

ns_sched_time_ok() {
  printf '%s' "$1" | grep -Eq '^(0[0-9]|1[0-9]|2[0-3]):[0-5][0-9]$'
}

ns_sched_utc_ok() {
  local v="$1" d t
  printf '%s' "$v" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$' || return 1
  d="${v%%T*}"
  t="${v#*T}"
  t="${t%Z}"
  ns_sched_date_ok "$d" || return 1
  printf '%s' "$t" | grep -Eq '^(0[0-9]|1[0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]$'
}

ns_sched_id_ok() {
  printf '%s' "$1" | grep -Eq '^[a-z][a-z0-9]{3}$'
}

# Prints the canonical whole number, or fails. Leading zeros are not stored.
ns_sched_whole() {
  local v="$1" min="$2" max="$3" n
  case "$v" in
    '' | *[!0-9]*) return 1 ;;
  esac
  [ "${#v}" -le 9 ] || return 1
  n=$((10#$v)) || return 1
  [ "$n" -ge "$min" ] && [ "$n" -le "$max" ] || return 1
  printf '%s' "$n"
}

ns_sched_plain() {
  local s="$1" max="$2"
  [ -n "$s" ] || return 1
  [ "${#s}" -le "$max" ] || return 1
  printf '%s' "$s" | grep -q '[[:cntrl:]]' && return 1
  return 0
}

ns_sched_no_marker() {
  printf '%s\n' "$1" | awk 'BEGIN { e = 0 } $0 == "## Prompt" || $0 == "## Context" { e = 1 } END { exit e }'
}

ns_sched_weekdays_norm() {
  printf '%s' "$1" | awk '
    BEGIN {
      order[1] = "mon"; order[2] = "tue"; order[3] = "wed"; order[4] = "thu"
      order[5] = "fri"; order[6] = "sat"; order[7] = "sun"
      name["mon"] = "mon"; name["monday"] = "mon"
      name["tue"] = "tue"; name["tues"] = "tue"; name["tuesday"] = "tue"
      name["wed"] = "wed"; name["wednesday"] = "wed"
      name["thu"] = "thu"; name["thur"] = "thu"; name["thurs"] = "thu"; name["thursday"] = "thu"
      name["fri"] = "fri"; name["friday"] = "fri"
      name["sat"] = "sat"; name["saturday"] = "sat"
      name["sun"] = "sun"; name["sunday"] = "sun"
    }
    {
      n = split($0, parts, ",")
      if (n < 1) exit 1
      for (i = 1; i <= n; i++) {
        s = parts[i]
        gsub(/^[ \t]+|[ \t]+$/, "", s)
        low = tolower(s)
        if (!(low in name)) exit 1
        have[name[low]] = 1
      }
      out = ""
      for (i = 1; i <= 7; i++) if (have[order[i]]) out = out (out == "" ? "" : ",") order[i]
      if (out == "") exit 1
      printf "%s", out
    }
  '
}

ns_sched_projects_norm() {
  printf '%s' "$1" | awk '
    {
      n = split($0, parts, ",")
      if (n < 1) exit 1
      out = ""
      for (i = 1; i <= n; i++) {
        s = parts[i]
        gsub(/^[ \t]+|[ \t]+$/, "", s)
        if (s == "" || length(s) > 512) exit 1
        if (index(s, "\r") || index(s, "\n")) exit 1
        out = out (out == "" ? "" : ",") s
      }
      if (out == "") exit 1
      printf "%s", out
    }
  '
}

ns_sched_zone_ok() {
  [ "${#1}" -le 64 ] || return 1
  printf '%s' "$1" | grep -Eq '^[A-Za-z0-9_][A-Za-z0-9_+-]*(/[A-Za-z0-9_][A-Za-z0-9_+-]*)*$'
}

ns_sched_skill_ok() {
  printf '%s' "$1" | grep -Eq '^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$'
}

ns_sched_when_text() {
  local cadence="$1" every="$2" time="$3" weekdays="$4" monthday="$5" date="$6"
  case "$cadence" in
    minutes)
      if [ "$every" = 1 ]; then printf 'every 1 minute'; else printf 'every %s minutes' "$every"; fi
      ;;
    hours)
      if [ "$every" = 1 ]; then printf 'every 1 hour'; else printf 'every %s hours' "$every"; fi
      ;;
    daily) printf 'daily at %s' "$time" ;;
    weekly) printf 'weekly on %s at %s' "$weekdays" "$time" ;;
    monthly) printf 'monthly on %s at %s' "$monthday" "$time" ;;
    once)
      if [ -n "$time" ]; then printf 'once on %s at %s' "$date" "$time"
      else printf 'once on %s' "$date"; fi
      ;;
    *) return 1 ;;
  esac
}

ns_sched_utc_now() { date -u '+%Y-%m-%dT%H:%M:%SZ'; }

# Resolve the workspace once, in this shell. A refusal here must exit this shell:
# a command substitution would swallow it and the verb would keep going.
ns_sched_prepare() {
  local host
  [ -n "${NS_SCHED_WS-}" ] && return 0
  host="$PROJECT"
  cd "$host" 2>/dev/null || ns_sched_die "cannot cd to $host"
  host="$(pwd)"
  if [ -e "$host/.nightshift-link" ] || [ -L "$host/.nightshift-link" ]; then
    if ! host="$(ns_workspace_root "$host")"; then
      ns_sched_die "invalid .nightshift-link at $host — Nightshift will not guess a workspace"
    fi
  fi
  NS_SCHED_WS="$host"
}

# Sets NS_SCHED_PROJECT_DIR. Empty when this workspace has no site. A malformed
# site is refused: a record is not written into state the rest of the tool rejects.
ns_sched_project_dir() {
  local ns kind
  [ -n "${NS_SCHED_PROJECT_READY-}" ] && return 0
  ns_sched_prepare
  ns="$NS_SCHED_WS/.nightshift"
  if [ ! -d "$ns" ]; then
    NS_SCHED_PROJECT_DIR=""
    NS_SCHED_PROJECT_READY=1
    return 0
  fi
  kind="$(ns_state_kind "$NS_SCHED_WS")"
  case "$kind" in
    malformed | future) ns_sched_die "$(ns_state_refuse_message "$kind")" ;;
  esac
  if ! NS_SCHED_PROJECT_DIR="$(ns_layout_path "$ns" schedules 2>/dev/null)"; then
    NS_SCHED_PROJECT_DIR="$ns/schedules"
  fi
  NS_SCHED_PROJECT_READY=1
}

ns_sched_person_dir() {
  printf '%s/schedules' "$(ns_catalog_user_root)"
}

# Sets NS_SCHED_DIR. Refuses a project schedule when the workspace has no site.
ns_sched_dir_for() {
  case "$1" in
    project)
      ns_sched_project_dir
      if [ -z "$NS_SCHED_PROJECT_DIR" ]; then
        ns_sched_die "no .nightshift at $NS_SCHED_WS — run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)"
      fi
      NS_SCHED_DIR="$NS_SCHED_PROJECT_DIR"
      ;;
    person)
      NS_SCHED_DIR="$(ns_sched_person_dir)"
      ;;
    *) ns_sched_die "--scope must be project or person" ;;
  esac
}

ns_sched_unlock() {
  [ -n "${NS_SCHED_LOCK_DIR-}" ] || return 0
  ns_pid_unlock "$NS_SCHED_LOCK_DIR"
  NS_SCHED_LOCK_DIR=""
}

# Two writers (a person and a session, or the two runtimes) share one pid lock per
# schedules directory. The same directory is what the other runtime locks.
ns_sched_lock() {
  local dir="$1"
  mkdir -p "$dir" || ns_sched_die "cannot create $dir"
  if [ -L "$dir" ]; then
    ns_sched_die "schedules directory is a link: $dir"
  fi
  ns_pid_lock "$dir/.lock.d" || ns_sched_die "the schedule lock is busy"
  NS_SCHED_LOCK_DIR="$dir/.lock.d"
  trap ns_sched_unlock EXIT
}

ns_sched_filename() {
  local slug
  slug="$(ns_receipt_slug "$1")"
  if [ -n "$slug" ]; then
    printf '%s-%s.md' "$slug" "$2"
  else
    printf 'schedule-%s.md' "$2"
  fi
}

ns_sched_find_in() {
  local dir="$1" id="$2" f
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 1
  for f in "$dir"/*-"$id".md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_record_header_get "$f" id)" = "$id" ] || continue
    printf '%s\n' "$f"
    return 0
  done
  return 1
}

# Sets NS_HIT_SCOPE and NS_HIT_FILE. Fails when the id is in neither place.
# Dies when it is in both and no scope was given.
ns_sched_find_schedule() {
  local id="$1" scope="$2" pf="" uf="" n=0
  NS_HIT_SCOPE=""
  NS_HIT_FILE=""
  ns_sched_project_dir
  case "$scope" in
    '' | project)
      if [ -n "$NS_SCHED_PROJECT_DIR" ] && pf="$(ns_sched_find_in "$NS_SCHED_PROJECT_DIR" "$id")"; then
        NS_HIT_SCOPE=project
        NS_HIT_FILE="$pf"
        n=$((n + 1))
      fi
      ;;
  esac
  case "$scope" in
    '' | person)
      if uf="$(ns_sched_find_in "$(ns_sched_person_dir)" "$id")"; then
        if [ "$n" -eq 1 ]; then
          ns_sched_die "$id is both a project schedule and a person schedule; pass --scope"
        fi
        NS_HIT_SCOPE=person
        NS_HIT_FILE="$uf"
        n=$((n + 1))
      fi
      ;;
  esac
  [ "$n" -eq 1 ]
}

ns_sched_new_id() {
  local dir="$1" kind="$2" id tries=0
  while [ "$tries" -lt 64 ]; do
    tries=$((tries + 1))
    id="$(od -An -N4 -tu1 /dev/urandom 2>/dev/null | awk -f "$NS_STATE_LIB/state-item-new-id.awk")" || return 1
    ns_sched_id_ok "$id" || return 1
    if [ "$kind" = schedule ]; then
      ns_sched_find_in "$dir" "$id" >/dev/null && continue
    else
      ns_sched_run_taken "$dir" "$id" && continue
    fi
    printf '%s' "$id"
    return 0
  done
  return 1
}

ns_sched_run_taken() {
  local dir="$1" id="$2" d f
  [ -d "$dir/runs" ] && [ ! -L "$dir/runs" ] || return 1
  for d in "$dir"/runs/*/; do
    [ -d "$d" ] && [ ! -L "${d%/}" ] || continue
    f="${d}${id}.md"
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_record_header_get "$f" id)" = "$id" ] && return 0
  done
  return 1
}

# Reads the new file on stdin. Status 1 after a message. A pipeline runs this in a
# subshell, so it returns rather than exiting. The caller copies both PIPESTATUS
# slots in one assignment: a later test would replace the array.
ns_sched_write_atomic() {
  local dest="$1" tmp
  tmp="$(dirname "$dest")/.${$}.$(od -An -N4 -tu1 /dev/urandom 2>/dev/null | tr -d ' \n').tmp"
  cat >"$tmp" || { rm -f "$tmp"; printf 'schedule: cannot write %s\n' "$dest" >&2; return 1; }
  if [ -L "$dest" ]; then
    rm -f "$tmp"
    printf 'schedule: refusing to replace a link: %s\n' "$dest" >&2
    return 1
  fi
  mv "$tmp" "$dest" || { rm -f "$tmp"; printf 'schedule: cannot write %s\n' "$dest" >&2; return 1; }
}

ns_sched_load_prompt() {
  local f="$1" body parsed
  NS_R_prompt=""
  NS_R_context=""
  [ "$(ns_record_header_get "$f" kind)" = prompt ] || return 0
  body="$(ns_record_header_body "$f")"
  parsed="$(printf '%s' "$body" | awk '
    BEGIN { phase = "title" }
    phase == "title" { phase = "aftertitle"; next }
    phase == "aftertitle" && $0 == "" { phase = "mark"; next }
    phase == "aftertitle" { phase = "mark" }
    phase == "mark" && $0 == "## Prompt" { phase = "afterprompt"; next }
    phase == "mark" { exit 2 }
    phase == "afterprompt" && $0 == "" { phase = "prompt"; next }
    phase == "afterprompt" { phase = "prompt" }
    phase == "prompt" && $0 == "## Context" { phase = "aftercontext"; next }
    phase == "prompt" { p = p (seenp ? "\n" : "") $0; seenp = 1; next }
    phase == "aftercontext" && $0 == "" { phase = "context"; next }
    phase == "aftercontext" { phase = "context" }
    phase == "context" { c = c (seenc ? "\n" : "") $0; seenc = 1; next }
    END {
      if (phase == "title" || phase == "aftertitle" || phase == "mark") exit 2
      printf "%s\034%s", p, c
    }
  ')" || ns_sched_die "schedule record has no prompt: $f"
  NS_R_prompt="${parsed%%$'\034'*}"
  NS_R_context="${parsed#*$'\034'}"
}

ns_sched_load_schedule() {
  local f="$1"
  NS_R_id="$(ns_record_header_get "$f" id)"
  NS_R_scope="$(ns_record_header_get "$f" scope)"
  NS_R_name="$(ns_record_header_get "$f" name)"
  NS_R_status="$(ns_record_header_get "$f" status)"
  [ -n "$NS_R_status" ] || NS_R_status=active
  NS_R_cadence="$(ns_record_header_get "$f" cadence)"
  NS_R_every="$(ns_record_header_get "$f" every)"
  NS_R_time="$(ns_record_header_get "$f" time)"
  NS_R_weekdays="$(ns_record_header_get "$f" weekdays)"
  NS_R_monthday="$(ns_record_header_get "$f" monthday)"
  NS_R_date="$(ns_record_header_get "$f" date)"
  NS_R_zone="$(ns_record_header_get "$f" timezone)"
  NS_R_kind="$(ns_record_header_get "$f" kind)"
  NS_R_skill="$(ns_record_header_get "$f" skill)"
  NS_R_plan="$(ns_record_header_get "$f" plan)"
  NS_R_host="$(ns_record_header_get "$f" host)"
  NS_R_model="$(ns_record_header_get "$f" model)"
  NS_R_effort="$(ns_record_header_get "$f" effort)"
  NS_R_overlap="$(ns_record_header_get "$f" overlap)"
  [ -n "$NS_R_overlap" ] || NS_R_overlap=skip
  NS_R_missed="$(ns_record_header_get "$f" missed)"
  [ -n "$NS_R_missed" ] || NS_R_missed=run
  NS_R_limit="$(ns_record_header_get "$f" limit)"
  NS_R_until="$(ns_record_header_get "$f" until)"
  NS_R_projects="$(ns_record_header_get "$f" projects)"
  NS_R_created="$(ns_record_header_get "$f" created)"
  ns_sched_load_prompt "$f"
}

ns_sched_blank_schedule() {
  NS_R_id=""
  NS_R_scope="project"
  NS_R_name=""
  NS_R_status="active"
  NS_R_cadence=""
  NS_R_every=""
  NS_R_time=""
  NS_R_weekdays=""
  NS_R_monthday=""
  NS_R_date=""
  NS_R_zone=""
  NS_R_kind=""
  NS_R_skill=""
  NS_R_plan=""
  NS_R_host=""
  NS_R_model=""
  NS_R_effort=""
  NS_R_overlap="skip"
  NS_R_missed="run"
  NS_R_limit=""
  NS_R_until=""
  NS_R_projects=""
  NS_R_created=""
  NS_R_prompt=""
  NS_R_context=""
}

ns_sched_opt_line() {
  local key="$1" value="$2"
  [ -n "$value" ] || return 0
  printf '%s: %s\n' "$key" "$value"
}

ns_sched_render_schedule() {
  printf '%s\n' '---'
  printf 'id: %s\n' "$NS_R_id"
  printf 'scope: %s\n' "$NS_R_scope"
  printf 'name: %s\n' "$NS_R_name"
  printf 'status: %s\n' "$NS_R_status"
  printf 'cadence: %s\n' "$NS_R_cadence"
  ns_sched_opt_line every "$NS_R_every"
  ns_sched_opt_line time "$NS_R_time"
  ns_sched_opt_line weekdays "$NS_R_weekdays"
  ns_sched_opt_line monthday "$NS_R_monthday"
  ns_sched_opt_line date "$NS_R_date"
  ns_sched_opt_line timezone "$NS_R_zone"
  printf 'kind: %s\n' "$NS_R_kind"
  ns_sched_opt_line skill "$NS_R_skill"
  ns_sched_opt_line plan "$NS_R_plan"
  ns_sched_opt_line host "$NS_R_host"
  ns_sched_opt_line model "$NS_R_model"
  ns_sched_opt_line effort "$NS_R_effort"
  printf 'overlap: %s\n' "$NS_R_overlap"
  printf 'missed: %s\n' "$NS_R_missed"
  ns_sched_opt_line limit "$NS_R_limit"
  ns_sched_opt_line until "$NS_R_until"
  ns_sched_opt_line projects "$NS_R_projects"
  printf 'created: %s\n' "$NS_R_created"
  printf '%s\n' '---'
  printf '# %s\n' "$NS_R_name"
  if [ "$NS_R_kind" = prompt ]; then
    printf '\n## Prompt\n\n%s' "$NS_R_prompt"
    if [ -n "$NS_R_context" ]; then
      printf '\n## Context\n\n%s' "$NS_R_context"
    fi
  fi
  printf '\n'
}

ns_sched_print_text() {
  local key="$1" value="$2"
  [ -n "$value" ] || return 0
  case "$value" in
    *$'\n'*) printf '%s:\n%s\n' "$key" "$value" ;;
    *) printf '%s: %s\n' "$key" "$value" ;;
  esac
}

ns_sched_run_lines() {
  local dir="$1" sid="$2" f id started outcome ended
  [ -d "$dir/runs/$sid" ] && [ ! -L "$dir/runs/$sid" ] || return 0
  for f in "$dir"/runs/"$sid"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    id="$(ns_record_header_get "$f" id)"
    [ -n "$id" ] || continue
    started="$(ns_record_header_get "$f" started)"
    outcome="$(ns_record_header_get "$f" outcome)"
    ended="$(ns_record_header_get "$f" ended)"
    printf '%s\t%s\t%s\t%s\n' "$started" "$id" "$outcome" "$ended"
  done | LC_ALL=C sort | awk -F '\t' '{ printf "%s\t%s\t%s\t%s\n", $2, $3, $1, $4 }'
}

ns_sched_print_schedule() {
  local f="$1" dir when runs
  ns_sched_load_schedule "$f"
  dir="$(dirname "$f")"
  when="$(ns_sched_when_text "$NS_R_cadence" "$NS_R_every" "$NS_R_time" "$NS_R_weekdays" "$NS_R_monthday" "$NS_R_date" || true)"
  [ -n "$when" ] || when="$NS_R_cadence"
  printf 'schedule %s\n' "$NS_R_id"
  printf 'file: %s\n' "$f"
  printf 'scope: %s\n' "$NS_R_scope"
  printf 'name: %s\n' "$NS_R_name"
  printf 'status: %s\n' "$NS_R_status"
  printf 'cadence: %s\n' "$NS_R_cadence"
  ns_sched_print_text every "$NS_R_every"
  ns_sched_print_text time "$NS_R_time"
  ns_sched_print_text weekdays "$NS_R_weekdays"
  ns_sched_print_text monthday "$NS_R_monthday"
  ns_sched_print_text date "$NS_R_date"
  ns_sched_print_text timezone "$NS_R_zone"
  printf 'kind: %s\n' "$NS_R_kind"
  ns_sched_print_text skill "$NS_R_skill"
  ns_sched_print_text plan "$NS_R_plan"
  ns_sched_print_text host "$NS_R_host"
  ns_sched_print_text model "$NS_R_model"
  ns_sched_print_text effort "$NS_R_effort"
  printf 'overlap: %s\n' "$NS_R_overlap"
  printf 'missed: %s\n' "$NS_R_missed"
  ns_sched_print_text limit "$NS_R_limit"
  ns_sched_print_text until "$NS_R_until"
  ns_sched_print_text projects "$NS_R_projects"
  printf 'created: %s\n' "$NS_R_created"
  printf 'when: %s\n' "$when"
  ns_sched_print_text prompt "$NS_R_prompt"
  ns_sched_print_text context "$NS_R_context"
  runs="$(ns_sched_run_lines "$dir" "$NS_R_id")"
  if [ -n "$runs" ]; then
    printf 'runs:\n%s\n' "$runs"
  else
    printf 'runs: none\n'
  fi
}

ns_sched_validate_schedule() {
  local extra=""
  ns_sched_plain "$NS_R_name" 200 || ns_sched_die "--name needs one line, at most 200 characters"
  case "$NS_R_scope" in
    project | person) ;;
    *) ns_sched_die "--scope must be project or person" ;;
  esac
  case "$NS_R_status" in
    active | paused) ;;
    *) ns_sched_die "status must be active or paused" ;;
  esac
  case "$NS_R_cadence" in
    minutes | hours)
      [ -n "$NS_R_every" ] || ns_sched_die "--cadence $NS_R_cadence needs --every"
      extra="${NS_R_time}${NS_R_weekdays}${NS_R_monthday}${NS_R_date}"
      [ -z "$extra" ] || ns_sched_die "--cadence $NS_R_cadence only takes --every"
      ;;
    daily)
      [ -n "$NS_R_time" ] || ns_sched_die "--cadence daily needs --time"
      extra="${NS_R_every}${NS_R_weekdays}${NS_R_monthday}${NS_R_date}"
      [ -z "$extra" ] || ns_sched_die "--cadence daily only takes --time"
      ;;
    weekly)
      [ -n "$NS_R_time" ] && [ -n "$NS_R_weekdays" ] || ns_sched_die "--cadence weekly needs --time and --weekdays"
      extra="${NS_R_every}${NS_R_monthday}${NS_R_date}"
      [ -z "$extra" ] || ns_sched_die "--cadence weekly only takes --time and --weekdays"
      ;;
    monthly)
      [ -n "$NS_R_time" ] && [ -n "$NS_R_monthday" ] || ns_sched_die "--cadence monthly needs --time and --monthday"
      extra="${NS_R_every}${NS_R_weekdays}${NS_R_date}"
      [ -z "$extra" ] || ns_sched_die "--cadence monthly only takes --time and --monthday"
      ;;
    once)
      [ -n "$NS_R_date" ] || ns_sched_die "--cadence once needs --date"
      extra="${NS_R_every}${NS_R_weekdays}${NS_R_monthday}"
      [ -z "$extra" ] || ns_sched_die "--cadence once only takes --date and --time"
      ;;
    *) ns_sched_die "--cadence must be minutes, hours, daily, weekly, monthly or once" ;;
  esac
  case "$NS_R_kind" in
    prompt)
      [ -n "$NS_R_prompt" ] || ns_sched_die "a prompt schedule needs --prompt"
      [ -z "$NS_R_plan" ] || ns_sched_die "pass --prompt or --plan, not both"
      ns_sched_no_marker "$NS_R_prompt" || ns_sched_die "prompt cannot contain a record heading"
      ns_sched_no_marker "$NS_R_context" || ns_sched_die "context cannot contain a record heading"
      ;;
    plan)
      [ -n "$NS_R_plan" ] || ns_sched_die "a plan schedule needs --plan"
      [ -z "$NS_R_prompt" ] || ns_sched_die "pass --prompt or --plan, not both"
      [ -z "$NS_R_skill" ] || ns_sched_die "--skill is only for a prompt"
      [ -z "$NS_R_context" ] || ns_sched_die "--context is only for a prompt"
      ;;
    *) ns_sched_die "a schedule needs --prompt or --plan" ;;
  esac
  case "$NS_R_overlap" in
    skip | queue) ;;
    *) ns_sched_die "--overlap must be skip or queue" ;;
  esac
  case "$NS_R_missed" in
    run | skip) ;;
    *) ns_sched_die "--missed must be run or skip" ;;
  esac
  if [ "$NS_R_scope" != person ] && [ -n "$NS_R_projects" ]; then
    ns_sched_die "--projects is only for a person-wide schedule"
  fi
  if [ -n "$NS_R_skill" ]; then
    ns_sched_skill_ok "$NS_R_skill" || ns_sched_die "--skill needs a skill name"
  fi
  if [ -n "$NS_R_zone" ]; then
    ns_sched_zone_ok "$NS_R_zone" || ns_sched_die "--timezone needs a name such as America/New_York"
  fi
  if [ -n "$NS_R_until" ]; then
    ns_sched_date_ok "$NS_R_until" || ns_sched_die "--until needs a real YYYY-MM-DD"
  fi
  if [ -n "$NS_R_time" ]; then
    ns_sched_time_ok "$NS_R_time" || ns_sched_die "--time needs a 24-hour HH:MM"
  fi
  if [ -n "$NS_R_date" ]; then
    ns_sched_date_ok "$NS_R_date" || ns_sched_die "--date needs a real YYYY-MM-DD"
  fi
}

ns_sched_apply_schedule_flags() {
  local got
  if ns_sched_seen prompt && ns_sched_seen plan; then
    ns_sched_die "pass --prompt or --plan, not both"
  fi
  if ns_sched_seen scope; then
    NS_R_scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  fi
  if ns_sched_seen name; then
    NS_R_name="$(ns_sched_trim "${NS_SCHED_NAME-}")"
  fi
  if ns_sched_seen cadence; then
    NS_R_cadence="$(ns_sched_trim "${NS_SCHED_CADENCE-}")"
    case "$NS_R_cadence" in
      minutes | hours)
        ns_sched_seen every || NS_R_every=""
        ns_sched_seen time || NS_R_time=""
        ns_sched_seen weekdays || NS_R_weekdays=""
        ns_sched_seen monthday || NS_R_monthday=""
        ns_sched_seen date || NS_R_date=""
        ;;
      daily)
        ns_sched_seen every || NS_R_every=""
        ns_sched_seen weekdays || NS_R_weekdays=""
        ns_sched_seen monthday || NS_R_monthday=""
        ns_sched_seen date || NS_R_date=""
        ;;
      weekly)
        ns_sched_seen every || NS_R_every=""
        ns_sched_seen monthday || NS_R_monthday=""
        ns_sched_seen date || NS_R_date=""
        ;;
      monthly)
        ns_sched_seen every || NS_R_every=""
        ns_sched_seen weekdays || NS_R_weekdays=""
        ns_sched_seen date || NS_R_date=""
        ;;
      once)
        ns_sched_seen every || NS_R_every=""
        ns_sched_seen weekdays || NS_R_weekdays=""
        ns_sched_seen monthday || NS_R_monthday=""
        ;;
    esac
  fi
  if ns_sched_seen every; then
    got="$(ns_sched_whole "$(ns_sched_trim "${NS_SCHED_EVERY-}")" 1 1000000)" || ns_sched_die "--every needs a whole number, at least 1"
    NS_R_every="$got"
  fi
  if ns_sched_seen time; then
    NS_R_time="$(ns_sched_trim "${NS_SCHED_TIME-}")"
  fi
  if ns_sched_seen weekdays; then
    got="$(ns_sched_weekdays_norm "$(ns_sched_trim "${NS_SCHED_WEEKDAYS-}")")" || ns_sched_die "--weekdays needs days such as mon,wed,fri"
    NS_R_weekdays="$got"
  fi
  if ns_sched_seen monthday; then
    got="$(ns_sched_whole "$(ns_sched_trim "${NS_SCHED_MONTHDAY-}")" 1 31)" || ns_sched_die "--monthday needs a day from 1 to 31"
    NS_R_monthday="$got"
  fi
  if ns_sched_seen date; then
    NS_R_date="$(ns_sched_trim "${NS_SCHED_DATE-}")"
  fi
  if ns_sched_seen timezone; then
    NS_R_zone="$(ns_sched_trim "${NS_SCHED_ZONE-}")"
  fi
  if ns_sched_seen prompt; then
    NS_R_kind=prompt
    NS_R_prompt="${NS_SCHED_PROMPT-}"
    NS_R_plan=""
  fi
  if ns_sched_seen plan; then
    NS_R_kind=plan
    NS_R_plan="$(ns_sched_trim "${NS_SCHED_PLAN-}")"
    NS_R_prompt=""
    NS_R_context=""
    NS_R_skill=""
  fi
  if ns_sched_seen skill; then
    NS_R_skill="$(ns_sched_trim "${NS_SCHED_SKILL-}")"
  fi
  if ns_sched_seen context; then
    NS_R_context="${NS_SCHED_CONTEXT-}"
  fi
  if ns_sched_seen host; then
    NS_R_host="$(ns_sched_trim "${NS_SCHED_HOST-}")"
    if [ -n "$NS_R_host" ]; then
      ns_sched_plain "$NS_R_host" 200 || ns_sched_die "--host needs one line, at most 200 characters"
    fi
  fi
  if ns_sched_seen model; then
    NS_R_model="$(ns_sched_trim "${NS_SCHED_MODEL-}")"
    if [ -n "$NS_R_model" ]; then
      ns_sched_plain "$NS_R_model" 200 || ns_sched_die "--model needs one line, at most 200 characters"
    fi
  fi
  if ns_sched_seen effort; then
    NS_R_effort="$(ns_sched_trim "${NS_SCHED_EFFORT-}")"
    if [ -n "$NS_R_effort" ]; then
      ns_sched_plain "$NS_R_effort" 200 || ns_sched_die "--effort needs one line, at most 200 characters"
    fi
  fi
  if ns_sched_seen overlap; then
    NS_R_overlap="$(ns_sched_trim "${NS_SCHED_OVERLAP-}")"
  fi
  if ns_sched_seen missed; then
    NS_R_missed="$(ns_sched_trim "${NS_SCHED_MISSED-}")"
  fi
  if ns_sched_seen limit; then
    NS_R_limit="$(ns_sched_trim "${NS_SCHED_LIMIT-}")"
    if [ -n "$NS_R_limit" ]; then
      NS_R_limit="$(ns_sched_whole "$NS_R_limit" 1 1000000)" || ns_sched_die "--limit needs a whole number of minutes, at least 1"
    fi
  fi
  if ns_sched_seen until; then
    NS_R_until="$(ns_sched_trim "${NS_SCHED_UNTIL-}")"
    if [ -n "$NS_R_until" ]; then
      NS_R_status=paused
    fi
  fi
  if ns_sched_seen projects; then
    NS_R_projects="$(ns_sched_trim "${NS_SCHED_PROJECTS-}")"
    if [ -n "$NS_R_projects" ]; then
      NS_R_projects="$(ns_sched_projects_norm "$NS_R_projects")" || ns_sched_die "--projects needs a comma-separated list"
    fi
  fi
  if [ -n "$NS_R_plan" ]; then
    ns_sched_plain "$NS_R_plan" 200 || ns_sched_die "--plan needs one line, at most 200 characters"
  fi
  if [ "${#NS_R_prompt}" -gt 16000 ] || [ "${#NS_R_context}" -gt 16000 ]; then
    ns_sched_die "prompt and context stay within 16000 characters"
  fi
}

ns_sched_save_schedule() {
  local dir="$1" old="$2" s0 s1
  NS_SAVED_FILE="$dir/$(ns_sched_filename "$NS_R_name" "$NS_R_id")"
  ns_sched_render_schedule | ns_sched_write_atomic "$NS_SAVED_FILE"
  s0=${PIPESTATUS[0]} s1=${PIPESTATUS[1]}
  [ "$s0" -eq 0 ] && [ "$s1" -eq 0 ] || exit 1
  if [ -n "$old" ] && [ "$old" != "$NS_SAVED_FILE" ]; then
    rm -f "$old"
  fi
}

ns_sched_locate_schedule() {
  local id="$1" scope="$2"
  ns_sched_id_ok "$id" || ns_sched_die "no schedule $id"
  ns_sched_find_schedule "$id" "$scope" || ns_sched_die "no schedule $id"
}

ns_sched_cmd_add_schedule() {
  local dir id
  [ -z "${NS_SCHED_POS-}" ] || ns_sched_die "add takes no positional id; pass --id"
  ns_sched_seen run && ns_sched_die "add of a schedule does not take --run"
  ns_sched_blank_schedule
  ns_sched_apply_schedule_flags
  [ -n "$NS_R_cadence" ] || ns_sched_die "add needs --cadence"
  [ -n "$NS_R_name" ] || ns_sched_die "add needs --name"
  ns_sched_validate_schedule
  ns_sched_dir_for "$NS_R_scope"
  dir="$NS_SCHED_DIR"
  ns_sched_lock "$dir"
  if ns_sched_seen id; then
    id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
    ns_sched_id_ok "$id" || ns_sched_die "--id must be a letter and three letters or digits"
    ns_sched_find_in "$dir" "$id" >/dev/null && ns_sched_die "schedule $id already exists"
  else
    id="$(ns_sched_new_id "$dir" schedule)" || ns_sched_die "could not give the schedule an id"
  fi
  NS_R_id="$id"
  NS_R_created="$(ns_local_now)"
  ns_sched_save_schedule "$dir" ""
  printf 'added schedule %s\n' "$id"
  ns_sched_print_schedule "$NS_SAVED_FILE"
}

ns_sched_cmd_change_schedule() {
  local id="${NS_SCHED_POS-}" scope dir old_scope
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "change needs an id"
  scope=""
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_locate_schedule "$id" "$scope"
  dir="$(dirname "$NS_HIT_FILE")"
  ns_sched_lock "$dir"
  ns_sched_locate_schedule "$id" "$NS_HIT_SCOPE"
  ns_sched_load_schedule "$NS_HIT_FILE"
  old_scope="$NS_R_scope"
  ns_sched_apply_schedule_flags
  if [ "$NS_R_scope" != "$old_scope" ]; then
    ns_sched_die "scope stays $old_scope; remove the schedule and add it again to move it"
  fi
  ns_sched_validate_schedule
  ns_sched_save_schedule "$dir" "$NS_HIT_FILE"
  printf 'updated schedule %s\n' "$NS_R_id"
  ns_sched_print_schedule "$NS_SAVED_FILE"
}

ns_sched_cmd_pause() {
  local id="${NS_SCHED_POS-}" scope until=""
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "pause needs an id"
  scope=""
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  if ns_sched_seen until; then
    until="$(ns_sched_trim "${NS_SCHED_UNTIL-}")"
    if [ -n "$until" ]; then
      ns_sched_date_ok "$until" || ns_sched_die "--until needs a real YYYY-MM-DD"
    fi
  fi
  ns_sched_locate_schedule "$id" "$scope"
  ns_sched_lock "$(dirname "$NS_HIT_FILE")"
  ns_sched_locate_schedule "$id" "$NS_HIT_SCOPE"
  ns_sched_load_schedule "$NS_HIT_FILE"
  NS_R_status=paused
  if ns_sched_seen until; then
    NS_R_until="$until"
  else
    NS_R_until=""
  fi
  ns_sched_validate_schedule
  ns_sched_save_schedule "$(dirname "$NS_HIT_FILE")" "$NS_HIT_FILE"
  printf 'updated schedule %s\n' "$NS_R_id"
  ns_sched_print_schedule "$NS_SAVED_FILE"
}

ns_sched_cmd_resume() {
  local id="${NS_SCHED_POS-}" scope
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "resume needs an id"
  scope=""
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_locate_schedule "$id" "$scope"
  ns_sched_lock "$(dirname "$NS_HIT_FILE")"
  ns_sched_locate_schedule "$id" "$NS_HIT_SCOPE"
  ns_sched_load_schedule "$NS_HIT_FILE"
  NS_R_status=active
  NS_R_until=""
  ns_sched_validate_schedule
  ns_sched_save_schedule "$(dirname "$NS_HIT_FILE")" "$NS_HIT_FILE"
  printf 'updated schedule %s\n' "$NS_R_id"
  ns_sched_print_schedule "$NS_SAVED_FILE"
}

ns_sched_cmd_remove_schedule() {
  local id="${NS_SCHED_POS-}" scope runs
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "remove needs an id"
  scope=""
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_locate_schedule "$id" "$scope"
  ns_sched_lock "$(dirname "$NS_HIT_FILE")"
  ns_sched_locate_schedule "$id" "$NS_HIT_SCOPE"
  if [ -L "$NS_HIT_FILE" ]; then
    ns_sched_die "refusing to remove a link: $NS_HIT_FILE"
  fi
  runs="$(dirname "$NS_HIT_FILE")/runs/$id"
  if [ -L "$runs" ]; then
    ns_sched_die "runs for $id are a link; not removing"
  fi
  if [ -d "$runs" ]; then
    rm -rf "$runs" || ns_sched_die "cannot remove runs for $id"
  fi
  rm -f "$NS_HIT_FILE" || ns_sched_die "cannot remove schedule $id"
  printf 'removed schedule %s\n' "$id"
}

ns_sched_list_dir() {
  local scope="$1" dir="$2" f id name status cadence every time weekdays monthday date when
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    id="$(ns_record_header_get "$f" id)"
    cadence="$(ns_record_header_get "$f" cadence)"
    [ -n "$id" ] && [ -n "$cadence" ] || continue
    name="$(ns_record_header_get "$f" name)"
    status="$(ns_record_header_get "$f" status)"
    [ -n "$status" ] || status=active
    every="$(ns_record_header_get "$f" every)"
    time="$(ns_record_header_get "$f" time)"
    weekdays="$(ns_record_header_get "$f" weekdays)"
    monthday="$(ns_record_header_get "$f" monthday)"
    date="$(ns_record_header_get "$f" date)"
    when="$(ns_sched_when_text "$cadence" "$every" "$time" "$weekdays" "$monthday" "$date" || true)"
    [ -n "$when" ] || when="$cadence"
    printf '%s\t%s\t%s\t%s\t%s\n' "$id" "$scope" "$name" "$status" "$when"
  done | LC_ALL=C sort | awk -F '\t' '{ printf "%s\t%s\t%s\t%s\t%s\n", $2, $1, $3, $4, $5 }'
}

ns_sched_cmd_list() {
  local scope="all" lines="" part
  ns_sched_seen run && ns_sched_die "list does not take --run; pass --schedule to list runs"
  [ -z "${NS_SCHED_POS-}" ] || ns_sched_die "list takes no positional id; pass --schedule to list runs"
  if ns_sched_seen scope; then
    scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  fi
  if ns_sched_seen schedule; then
    ns_sched_cmd_list_runs "$scope"
    return 0
  fi
  case "$scope" in
    all | project | person) ;;
    *) ns_sched_die "--scope must be project, person or all" ;;
  esac
  if [ "$scope" = all ] || [ "$scope" = project ]; then
    ns_sched_project_dir
    if [ -n "$NS_SCHED_PROJECT_DIR" ]; then
      part="$(ns_sched_list_dir project "$NS_SCHED_PROJECT_DIR")"
      if [ -n "$part" ]; then
        lines="$part"
      fi
    fi
  fi
  if [ "$scope" = all ] || [ "$scope" = person ]; then
    part="$(ns_sched_list_dir person "$(ns_sched_person_dir)")"
    if [ -n "$part" ]; then
      lines="${lines:+$lines$'\n'}$part"
    fi
  fi
  if [ -n "$lines" ]; then
    printf '%s\n' "$lines"
  else
    printf 'none\n'
  fi
}

ns_sched_cmd_show_schedule() {
  local id="${NS_SCHED_POS-}" scope=""
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "show needs an id"
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_locate_schedule "$id" "$scope"
  ns_sched_print_schedule "$NS_HIT_FILE"
}

# --- runs -------------------------------------------------------------------

ns_sched_blank_run() {
  NS_U_id=""
  NS_U_schedule=""
  NS_U_started=""
  NS_U_ended=""
  NS_U_outcome=""
  NS_U_minutes=""
  NS_U_tokens=""
  NS_U_session=""
  NS_U_shift=""
  NS_U_note=""
  NS_U_file=""
}

ns_sched_load_run() {
  local f="$1" note
  NS_U_file="$f"
  NS_U_id="$(ns_record_header_get "$f" id)"
  NS_U_schedule="$(ns_record_header_get "$f" schedule)"
  NS_U_started="$(ns_record_header_get "$f" started)"
  NS_U_ended="$(ns_record_header_get "$f" ended)"
  NS_U_outcome="$(ns_record_header_get "$f" outcome)"
  NS_U_minutes="$(ns_record_header_get "$f" minutes)"
  NS_U_tokens="$(ns_record_header_get "$f" tokens)"
  NS_U_session="$(ns_record_header_get "$f" session)"
  NS_U_shift="$(ns_record_header_get "$f" shift)"
  note="$(ns_record_header_body "$f")"
  NS_U_note="${note%$'\n'}"
}

ns_sched_outcome_ok() {
  case "$1" in
    done | stopped | skipped | missed | failed) return 0 ;;
    *) return 1 ;;
  esac
}

ns_sched_validate_run() {
  ns_sched_id_ok "$NS_U_schedule" || ns_sched_die "a run needs the schedule it belongs to"
  ns_sched_utc_ok "$NS_U_started" || ns_sched_die "--started needs UTC, YYYY-MM-DDTHH:MM:SSZ"
  if [ -n "$NS_U_ended" ]; then
    ns_sched_utc_ok "$NS_U_ended" || ns_sched_die "--ended needs UTC, YYYY-MM-DDTHH:MM:SSZ"
  fi
  if [ -n "$NS_U_outcome" ]; then
    ns_sched_outcome_ok "$NS_U_outcome" || ns_sched_die "--outcome must be done, stopped, skipped, missed or failed"
  fi
  if [ -n "$NS_U_session" ]; then
    ns_sched_plain "$NS_U_session" 500 || ns_sched_die "--session needs one line, at most 500 characters"
  fi
  if [ -n "$NS_U_shift" ]; then
    ns_sched_plain "$NS_U_shift" 500 || ns_sched_die "--shift needs one line, at most 500 characters"
  fi
  [ "${#NS_U_note}" -le 16000 ] || ns_sched_die "note stays within 16000 characters"
  case "$NS_U_note" in
    *$'\n'"## Prompt" | *$'\n'"## Context") ns_sched_die "note cannot contain a record heading" ;;
  esac
}

ns_sched_render_run() {
  printf '%s\n' '---'
  printf 'id: %s\n' "$NS_U_id"
  printf 'schedule: %s\n' "$NS_U_schedule"
  printf 'started: %s\n' "$NS_U_started"
  ns_sched_opt_line ended "$NS_U_ended"
  ns_sched_opt_line outcome "$NS_U_outcome"
  ns_sched_opt_line minutes "$NS_U_minutes"
  ns_sched_opt_line tokens "$NS_U_tokens"
  ns_sched_opt_line session "$NS_U_session"
  ns_sched_opt_line shift "$NS_U_shift"
  printf '%s\n' '---'
  if [ -n "$NS_U_note" ]; then
    printf '%s\n' "$NS_U_note"
  fi
}

ns_sched_print_run() {
  ns_sched_load_run "$1"
  printf 'run %s\n' "$NS_U_id"
  printf 'file: %s\n' "$NS_U_file"
  printf 'schedule: %s\n' "$NS_U_schedule"
  printf 'started: %s\n' "$NS_U_started"
  ns_sched_print_text ended "$NS_U_ended"
  ns_sched_print_text outcome "$NS_U_outcome"
  ns_sched_print_text minutes "$NS_U_minutes"
  ns_sched_print_text tokens "$NS_U_tokens"
  ns_sched_print_text session "$NS_U_session"
  ns_sched_print_text shift "$NS_U_shift"
  ns_sched_print_text note "$NS_U_note"
}

ns_sched_apply_run_flags() {
  local got raw
  if ns_sched_seen schedule; then
    NS_U_schedule="$(ns_sched_trim "${NS_SCHED_OF-}")"
  fi
  if ns_sched_seen started; then
    NS_U_started="$(ns_sched_trim "${NS_SCHED_STARTED-}")"
  fi
  if ns_sched_seen ended; then
    NS_U_ended="$(ns_sched_trim "${NS_SCHED_ENDED-}")"
  fi
  if ns_sched_seen outcome; then
    NS_U_outcome="$(ns_sched_trim "${NS_SCHED_OUTCOME-}")"
  fi
  if ns_sched_seen minutes; then
    raw="$(ns_sched_trim "${NS_SCHED_MINUTES-}")"
    if [ -n "$raw" ]; then
      got="$(ns_sched_whole "$raw" 0 10000000)" || ns_sched_die "--minutes needs a whole number, zero or more"
      NS_U_minutes="$got"
    else
      NS_U_minutes=""
    fi
  fi
  if ns_sched_seen tokens; then
    raw="$(ns_sched_trim "${NS_SCHED_TOKENS-}")"
    if [ -n "$raw" ]; then
      got="$(ns_sched_whole "$raw" 0 100000000)" || ns_sched_die "--tokens needs a whole number, zero or more"
      NS_U_tokens="$got"
    else
      NS_U_tokens=""
    fi
  fi
  if ns_sched_seen session; then
    NS_U_session="$(ns_sched_trim "${NS_SCHED_SESSION-}")"
  fi
  if ns_sched_seen shift; then
    NS_U_shift="$(ns_sched_trim "${NS_SCHED_SHIFT-}")"
  fi
  if ns_sched_seen note; then
    NS_U_note="${NS_SCHED_NOTE-}"
  fi
}

# Sets NS_HIT_SCOPE, NS_HIT_DIR and NS_HIT_FILE for the one matching run.
# Fails when there is none. Dies when more than one schedule has that run id.
ns_sched_scan_runs() {
  local sc="$1" base="$2" id="$3" of="$4" d f sid
  [ -d "$base/runs" ] && [ ! -L "$base/runs" ] || return 0
  for d in "$base"/runs/*/; do
    [ -d "$d" ] && [ ! -L "${d%/}" ] || continue
    sid="$(basename "${d%/}")"
    ns_sched_id_ok "$sid" || continue
    [ -z "$of" ] || [ "$sid" = "$of" ] || continue
    f="${d}${id}.md"
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_record_header_get "$f" id)" = "$id" ] || continue
    if [ -n "$NS_HIT_FILE" ]; then
      ns_sched_die "run $id matches more than one schedule; pass --schedule"
    fi
    NS_HIT_SCOPE="$sc"
    NS_HIT_DIR="$base"
    NS_HIT_FILE="$f"
  done
}

ns_sched_find_runs() {
  local id="$1" scope="$2" of="$3"
  NS_HIT_SCOPE=""
  NS_HIT_DIR=""
  NS_HIT_FILE=""
  ns_sched_id_ok "$id" || return 1
  ns_sched_project_dir
  case "$scope" in
    '' | project)
      [ -z "$NS_SCHED_PROJECT_DIR" ] || ns_sched_scan_runs project "$NS_SCHED_PROJECT_DIR" "$id" "$of"
      ;;
  esac
  case "$scope" in
    '' | person)
      ns_sched_scan_runs person "$(ns_sched_person_dir)" "$id" "$of"
      ;;
  esac
  [ -n "$NS_HIT_FILE" ]
}

ns_sched_locate_run() {
  local id="$1" scope="$2" of="$3"
  ns_sched_find_runs "$id" "$scope" "$of" || ns_sched_die "no run $id"
}

ns_sched_save_run() {
  local dir="$1" s0 s1
  NS_SAVED_FILE="$dir/runs/$NS_U_schedule/$NS_U_id.md"
  mkdir -p "$(dirname "$NS_SAVED_FILE")" || ns_sched_die "cannot create $(dirname "$NS_SAVED_FILE")"
  if [ -L "$(dirname "$NS_SAVED_FILE")" ] || [ -L "$dir/runs" ]; then
    ns_sched_die "runs directory is a link"
  fi
  ns_sched_render_run | ns_sched_write_atomic "$NS_SAVED_FILE"
  s0=${PIPESTATUS[0]} s1=${PIPESTATUS[1]}
  [ "$s0" -eq 0 ] && [ "$s1" -eq 0 ] || exit 1
}

ns_sched_parent_schedule() {
  local of="$1" scope="$2"
  ns_sched_id_ok "$of" || ns_sched_die "no schedule $of"
  ns_sched_locate_schedule "$of" "$scope"
}

ns_sched_cmd_add_run() {
  local of scope="" id
  of="$(ns_sched_trim "${NS_SCHED_OF-}")"
  [ -n "$of" ] || ns_sched_die "add of a run needs --schedule"
  [ -z "${NS_SCHED_POS-}" ] || ns_sched_die "add takes no positional id; pass --id"
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  [ "$scope" != all ] || ns_sched_die "--scope must be project or person"
  ns_sched_parent_schedule "$of" "$scope"
  ns_sched_lock "$(dirname "$NS_HIT_FILE")"
  ns_sched_parent_schedule "$of" "$NS_HIT_SCOPE"
  ns_sched_blank_run
  NS_U_schedule="$of"
  NS_U_started="$(ns_sched_utc_now)"
  ns_sched_apply_run_flags
  NS_U_schedule="$of"
  [ -n "$NS_U_started" ] || NS_U_started="$(ns_sched_utc_now)"
  ns_sched_validate_run
  if ns_sched_seen id; then
    id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
    ns_sched_id_ok "$id" || ns_sched_die "--id must be a letter and three letters or digits"
    ns_sched_run_taken "$(dirname "$NS_HIT_FILE")" "$id" && ns_sched_die "run $id already exists"
  else
    id="$(ns_sched_new_id "$(dirname "$NS_HIT_FILE")" run)" || ns_sched_die "could not give the run an id"
  fi
  NS_U_id="$id"
  ns_sched_save_run "$(dirname "$NS_HIT_FILE")"
  printf 'added run %s\n' "$id"
  ns_sched_print_run "$NS_SAVED_FILE"
}

ns_sched_cmd_change_run() {
  local id="${NS_SCHED_POS-}" scope="" of="" old
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "change needs an id"
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_seen schedule && of="$(ns_sched_trim "${NS_SCHED_OF-}")"
  ns_sched_locate_run "$id" "$scope" "$of"
  ns_sched_lock "$NS_HIT_DIR"
  ns_sched_locate_run "$id" "$NS_HIT_SCOPE" "$of"
  ns_sched_load_run "$NS_HIT_FILE"
  old="$NS_U_schedule"
  ns_sched_apply_run_flags
  if [ "$NS_U_schedule" != "$old" ]; then
    ns_sched_die "a run stays on schedule $old"
  fi
  ns_sched_validate_run
  ns_sched_save_run "$NS_HIT_DIR"
  printf 'updated run %s\n' "$NS_U_id"
  ns_sched_print_run "$NS_SAVED_FILE"
}

ns_sched_cmd_list_runs() {
  local scope="$1" of id lines
  of="$(ns_sched_trim "${NS_SCHED_OF-}")"
  [ -n "$of" ] || ns_sched_die "list of runs needs --schedule"
  case "$scope" in
    all | '') scope="" ;;
    project | person) ;;
    *) ns_sched_die "--scope must be project, person or all" ;;
  esac
  ns_sched_parent_schedule "$of" "$scope"
  id="$(ns_record_header_get "$NS_HIT_FILE" id)"
  lines="$(ns_sched_run_lines "$(dirname "$NS_HIT_FILE")" "$id")"
  if [ -n "$lines" ]; then
    printf '%s\n' "$lines"
  else
    printf 'none\n'
  fi
}

ns_sched_cmd_show_run() {
  local id="${NS_SCHED_POS-}" scope="" of=""
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "show needs an id"
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_seen schedule && of="$(ns_sched_trim "${NS_SCHED_OF-}")"
  ns_sched_locate_run "$id" "$scope" "$of"
  ns_sched_print_run "$NS_HIT_FILE"
}

ns_sched_cmd_remove_run() {
  local id="${NS_SCHED_POS-}" scope="" of=""
  [ -n "$id" ] || id="$(ns_sched_trim "${NS_SCHED_GIVEN-}")"
  [ -n "$id" ] || ns_sched_die "remove needs an id"
  ns_sched_seen scope && scope="$(ns_sched_trim "${NS_SCHED_SCOPE-}")"
  ns_sched_seen schedule && of="$(ns_sched_trim "${NS_SCHED_OF-}")"
  ns_sched_locate_run "$id" "$scope" "$of"
  ns_sched_lock "$NS_HIT_DIR"
  ns_sched_locate_run "$id" "$NS_HIT_SCOPE" "$of"
  if [ -L "$NS_HIT_FILE" ]; then
    ns_sched_die "refusing to remove a link: $NS_HIT_FILE"
  fi
  rm -f "$NS_HIT_FILE" || ns_sched_die "cannot remove run $id"
  printf 'removed run %s\n' "$id"
}

ns_schedule_records_main() {
  local arg
  PROJECT="${PWD}"
  NS_SCHED_CMD=""
  NS_SCHED_POS=""
  NS_SCHED_SEEN=","
  NS_SCHED_SCOPE=""
  NS_SCHED_NAME=""
  NS_SCHED_CADENCE=""
  NS_SCHED_EVERY=""
  NS_SCHED_TIME=""
  NS_SCHED_WEEKDAYS=""
  NS_SCHED_MONTHDAY=""
  NS_SCHED_DATE=""
  NS_SCHED_ZONE=""
  NS_SCHED_PROMPT=""
  NS_SCHED_SKILL=""
  NS_SCHED_PLAN=""
  NS_SCHED_CONTEXT=""
  NS_SCHED_HOST=""
  NS_SCHED_MODEL=""
  NS_SCHED_EFFORT=""
  NS_SCHED_OVERLAP=""
  NS_SCHED_MISSED=""
  NS_SCHED_LIMIT=""
  NS_SCHED_UNTIL=""
  NS_SCHED_PROJECTS=""
  NS_SCHED_OF=""
  NS_SCHED_GIVEN=""
  NS_SCHED_OUTCOME=""
  NS_SCHED_STARTED=""
  NS_SCHED_ENDED=""
  NS_SCHED_MINUTES=""
  NS_SCHED_TOKENS=""
  NS_SCHED_SESSION=""
  NS_SCHED_SHIFT=""
  NS_SCHED_NOTE=""
  while [ $# -gt 0 ]; do
    arg="$1"
    case "$arg" in
      --project)
        [ $# -ge 2 ] || ns_sched_die "--project needs a value"
        PROJECT="$2"
        shift 2
        ;;
      --at | --agent | --target | --list | --remove | --preflight)
        ns_sched_die "a record command cannot be combined with $arg"
        ;;
      --scope)
        [ $# -ge 2 ] || ns_sched_die "--scope needs a value"
        NS_SCHED_SCOPE="$2"
        ns_sched_mark scope
        shift 2
        ;;
      --name)
        [ $# -ge 2 ] || ns_sched_die "--name needs a value"
        NS_SCHED_NAME="$2"
        ns_sched_mark name
        shift 2
        ;;
      --cadence)
        [ $# -ge 2 ] || ns_sched_die "--cadence needs a value"
        NS_SCHED_CADENCE="$2"
        ns_sched_mark cadence
        shift 2
        ;;
      --every)
        [ $# -ge 2 ] || ns_sched_die "--every needs a value"
        NS_SCHED_EVERY="$2"
        ns_sched_mark every
        shift 2
        ;;
      --time)
        [ $# -ge 2 ] || ns_sched_die "--time needs a value"
        NS_SCHED_TIME="$2"
        ns_sched_mark time
        shift 2
        ;;
      --weekdays)
        [ $# -ge 2 ] || ns_sched_die "--weekdays needs a value"
        NS_SCHED_WEEKDAYS="$2"
        ns_sched_mark weekdays
        shift 2
        ;;
      --monthday)
        [ $# -ge 2 ] || ns_sched_die "--monthday needs a value"
        NS_SCHED_MONTHDAY="$2"
        ns_sched_mark monthday
        shift 2
        ;;
      --date)
        [ $# -ge 2 ] || ns_sched_die "--date needs a value"
        NS_SCHED_DATE="$2"
        ns_sched_mark date
        shift 2
        ;;
      --timezone)
        [ $# -ge 2 ] || ns_sched_die "--timezone needs a value"
        NS_SCHED_ZONE="$2"
        ns_sched_mark timezone
        shift 2
        ;;
      --prompt)
        [ $# -ge 2 ] || ns_sched_die "--prompt needs a value"
        NS_SCHED_PROMPT="$2"
        ns_sched_mark prompt
        shift 2
        ;;
      --skill)
        [ $# -ge 2 ] || ns_sched_die "--skill needs a value"
        NS_SCHED_SKILL="$2"
        ns_sched_mark skill
        shift 2
        ;;
      --plan)
        [ $# -ge 2 ] || ns_sched_die "--plan needs a value"
        NS_SCHED_PLAN="$2"
        ns_sched_mark plan
        shift 2
        ;;
      --context)
        [ $# -ge 2 ] || ns_sched_die "--context needs a value"
        NS_SCHED_CONTEXT="$2"
        ns_sched_mark context
        shift 2
        ;;
      --host)
        [ $# -ge 2 ] || ns_sched_die "--host needs a value"
        NS_SCHED_HOST="$2"
        ns_sched_mark host
        shift 2
        ;;
      --model)
        [ $# -ge 2 ] || ns_sched_die "--model needs a value"
        NS_SCHED_MODEL="$2"
        ns_sched_mark model
        shift 2
        ;;
      --effort)
        [ $# -ge 2 ] || ns_sched_die "--effort needs a value"
        NS_SCHED_EFFORT="$2"
        ns_sched_mark effort
        shift 2
        ;;
      --overlap)
        [ $# -ge 2 ] || ns_sched_die "--overlap needs a value"
        NS_SCHED_OVERLAP="$2"
        ns_sched_mark overlap
        shift 2
        ;;
      --missed)
        [ $# -ge 2 ] || ns_sched_die "--missed needs a value"
        NS_SCHED_MISSED="$2"
        ns_sched_mark missed
        shift 2
        ;;
      --limit)
        [ $# -ge 2 ] || ns_sched_die "--limit needs a value"
        NS_SCHED_LIMIT="$2"
        ns_sched_mark limit
        shift 2
        ;;
      --until)
        [ $# -ge 2 ] || ns_sched_die "--until needs a value"
        NS_SCHED_UNTIL="$2"
        ns_sched_mark until
        shift 2
        ;;
      --projects)
        [ $# -ge 2 ] || ns_sched_die "--projects needs a value"
        NS_SCHED_PROJECTS="$2"
        ns_sched_mark projects
        shift 2
        ;;
      --schedule)
        [ $# -ge 2 ] || ns_sched_die "--schedule needs a value"
        NS_SCHED_OF="$2"
        ns_sched_mark schedule
        shift 2
        ;;
      --id)
        [ $# -ge 2 ] || ns_sched_die "--id needs a value"
        NS_SCHED_GIVEN="$2"
        ns_sched_mark id
        shift 2
        ;;
      --outcome)
        [ $# -ge 2 ] || ns_sched_die "--outcome needs a value"
        NS_SCHED_OUTCOME="$2"
        ns_sched_mark outcome
        shift 2
        ;;
      --started)
        [ $# -ge 2 ] || ns_sched_die "--started needs a value"
        NS_SCHED_STARTED="$2"
        ns_sched_mark started
        shift 2
        ;;
      --ended)
        [ $# -ge 2 ] || ns_sched_die "--ended needs a value"
        NS_SCHED_ENDED="$2"
        ns_sched_mark ended
        shift 2
        ;;
      --minutes)
        [ $# -ge 2 ] || ns_sched_die "--minutes needs a value"
        NS_SCHED_MINUTES="$2"
        ns_sched_mark minutes
        shift 2
        ;;
      --tokens)
        [ $# -ge 2 ] || ns_sched_die "--tokens needs a value"
        NS_SCHED_TOKENS="$2"
        ns_sched_mark tokens
        shift 2
        ;;
      --session)
        [ $# -ge 2 ] || ns_sched_die "--session needs a value"
        NS_SCHED_SESSION="$2"
        ns_sched_mark session
        shift 2
        ;;
      --shift)
        [ $# -ge 2 ] || ns_sched_die "--shift needs a value"
        NS_SCHED_SHIFT="$2"
        ns_sched_mark shift
        shift 2
        ;;
      --note)
        [ $# -ge 2 ] || ns_sched_die "--note needs a value"
        NS_SCHED_NOTE="$2"
        ns_sched_mark note
        shift 2
        ;;
      --run)
        ns_sched_mark run
        shift
        ;;
      add | list | show | change | pause | resume | remove)
        [ -z "$NS_SCHED_CMD" ] || ns_sched_die "one record command at a time"
        NS_SCHED_CMD="$arg"
        shift
        ;;
      --*)
        ns_sched_die "unknown argument: $arg"
        ;;
      *)
        [ -n "$NS_SCHED_CMD" ] || ns_sched_die "unknown argument: $arg"
        [ -z "$NS_SCHED_POS" ] || ns_sched_die "unknown argument: $arg"
        NS_SCHED_POS="$arg"
        shift
        ;;
    esac
  done

  [ -n "$NS_SCHED_CMD" ] || ns_sched_die "missing a record command"
  if ns_sched_seen id && [ -n "$NS_SCHED_POS" ] && [ "$NS_SCHED_POS" != "$NS_SCHED_GIVEN" ]; then
    ns_sched_die "pass the id once"
  fi

  ns_sched_run_fields() {
    ns_sched_seen outcome || ns_sched_seen started || ns_sched_seen ended || ns_sched_seen minutes \
      || ns_sched_seen tokens || ns_sched_seen session || ns_sched_seen shift || ns_sched_seen note
  }

  case "$NS_SCHED_CMD" in
    add)
      if ns_sched_seen schedule || ns_sched_run_fields; then
        ns_sched_cmd_add_run
      else
        ns_sched_cmd_add_schedule
      fi
      ;;
    list) ns_sched_cmd_list ;;
    show)
      if ns_sched_seen run; then ns_sched_cmd_show_run; else ns_sched_cmd_show_schedule; fi
      ;;
    change)
      if ns_sched_seen run; then
        ns_sched_cmd_change_run
      else
        ns_sched_run_fields && ns_sched_die "pass --run to change a run record"
        ns_sched_cmd_change_schedule
      fi
      ;;
    pause)
      ns_sched_seen run && ns_sched_die "pause does not take --run"
      ns_sched_cmd_pause
      ;;
    resume)
      ns_sched_seen run && ns_sched_die "resume does not take --run"
      ns_sched_cmd_resume
      ;;
    remove)
      if ns_sched_seen run; then ns_sched_cmd_remove_run; else ns_sched_cmd_remove_schedule; fi
      ;;
    *) ns_sched_die "unknown argument: $NS_SCHED_CMD" ;;
  esac
  exit 0
}
