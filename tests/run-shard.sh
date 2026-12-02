#!/usr/bin/env bash
# Run one shard of the bats suite.
# Usage: tests/run-shard.sh SHARD TOTAL [--list|--balance-report]
#   SHARD            — 1-indexed shard number
#   TOTAL            — number of shards (CI matrix size or local parallel job count)
#   --list           — print assigned files and exit
#   --balance-report — print the schedule replay for this file list and exit
#
# NIGHTSHIFT_SHARD_JOBS (default 1) runs that many Bats files at once: the shard's
# files are packed onto that many lanes by the same costs, each lane runs its files
# in turn, and every file's output is printed whole once all lanes finish.
#
# Files are enumerated in locale-independent path order and packed onto the
# shard with the smallest historical cost. The cost of a file is the median of
# its samples in tests/shard-timings/<platform>.tsv and <platform>-*.tsv.
# A file with no sample takes the median of the known costs, and at least one
# second, so a new file is neither free nor larger than the known set.
# With no samples every file weighs the same and the packing is round-robin.
set -euo pipefail

usage() {
  echo "usage: tests/run-shard.sh SHARD TOTAL [--list|--balance-report]" >&2
}

shard="${1:?shard number required (1-indexed)}"
total="${2:?total shards required}"
mode=run
case "${3:-}" in
  "") mode=run ;;
  --list) mode=list ;;
  --balance-report) mode=report ;;
  *)
    usage
    exit 2
    ;;
esac

jobs="${NIGHTSHIFT_SHARD_JOBS:-1}"
case "$jobs" in
  "" | *[!0-9]* | 0)
    echo "NIGHTSHIFT_SHARD_JOBS must be a positive whole number, got '$jobs'" >&2
    exit 2
    ;;
esac

case "$shard$total" in
  *[!0-9]*)
    usage
    exit 2
    ;;
esac

if [ "$shard" -lt 1 ] || [ "$shard" -gt "$total" ] || [ "$total" -lt 1 ]; then
  echo "shard must be 1..$total" >&2
  exit 2
fi

invoke="$(pwd)"
abs_path() {
  case "$1" in
    /*) printf '%s\n' "$1" ;;
    *) printf '%s\n' "$invoke/$1" ;;
  esac
}

platform=other
if [ -n "${NIGHTSHIFT_SHARD_PLATFORM:-}" ]; then
  platform="$NIGHTSHIFT_SHARD_PLATFORM"
else
  case "$(uname -s)" in
    Darwin) platform=macos ;;
    Linux) platform=linux ;;
  esac
fi

timing_dir="tests/shard-timings"
if [ -n "${NIGHTSHIFT_SHARD_TIMINGS:-}" ]; then
  timing_dir="$(abs_path "$NIGHTSHIFT_SHARD_TIMINGS")"
fi
file_list_src=""
if [ -n "${NIGHTSHIFT_SHARD_FILES:-}" ]; then
  file_list_src="$(abs_path "$NIGHTSHIFT_SHARD_FILES")"
fi

record="${NIGHTSHIFT_SHARD_RECORD:-1}"
# The suite tests this runner too; its own settings must not reach the files it runs.
unset NIGHTSHIFT_SHARD_JOBS NIGHTSHIFT_SHARD_FILES NIGHTSHIFT_SHARD_PLATFORM \
  NIGHTSHIFT_SHARD_TIMINGS NIGHTSHIFT_SHARD_RECORD

have_before=0
before_work=0
classified="${NIGHTSHIFT_CLASSIFIED_AT:-}"
case "$classified" in
  ""|*[!0-9]*) ;;
  *)
    now="$(date +%s)"
    if [ "$now" -ge "$classified" ]; then
      before_work=$((now - classified))
      have_before=1
    fi
    ;;
esac

cd "$(dirname "$0")/.."

tmp="$(mktemp -d "${TMPDIR:-/tmp}/ns-shard.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

if [ -n "$file_list_src" ]; then
  LC_ALL=C sort -u "$file_list_src" | sed '/^$/d' >"$tmp/files"
else
  find tests -name '*.bats' | LC_ALL=C sort >"$tmp/files"
fi

if [ ! -s "$tmp/files" ]; then
  echo "no bats tests yet" >&2
  exit 0
fi

# A comment keeps the samples file non-empty. An empty first file would make
# awk treat the file list as the samples.
printf '# samples\n' >"$tmp/samples"
if [ -d "$timing_dir" ]; then
  for sample in "$timing_dir/$platform.tsv" "$timing_dir/$platform"-*.tsv \
    "$timing_dir/observed/$platform"-shard-*.tsv; do
    [ -f "$sample" ] || continue
    cat "$sample" >>"$tmp/samples"
  done
fi

# path, median seconds, in file-list order. Unknown files take the median of
# the known medians, floored at 1.
awk '
  function insort(n,    i, j, tmp) {
    for (i = 2; i <= n; i++) {
      tmp = v[i]
      j = i - 1
      while (j >= 1 && v[j] > tmp) {
        v[j + 1] = v[j]
        j--
      }
      v[j + 1] = tmp
    }
  }
  function med(n,    i) {
    if (n <= 0) return 1
    for (i = 1; i <= n; i++) v[i] = a[i]
    insort(n)
    if (n % 2 == 1) return v[(n + 1) / 2]
    return int((v[n / 2] + v[n / 2 + 1]) / 2)
  }
  BEGIN { FS = "\t" }
  NR == FNR {
    if ($0 ~ /^#/ || $0 ~ /^[[:space:]]*$/) next
    if ($1 != "" && $2 ~ /^[0-9]+$/) {
      c[$1]++
      s[$1, c[$1]] = $2 + 0
    }
    next
  }
  {
    if ($0 ~ /^[[:space:]]*$/) next
    files[++nfiles] = $0
  }
  END {
    kn = 0
    for (p in c) {
      for (i = 1; i <= c[p]; i++) a[i] = s[p, i]
      known[++kn] = med(c[p])
      kw[p] = known[kn]
    }
    fb = 1
    if (kn > 0) {
      for (i = 1; i <= kn; i++) a[i] = known[i]
      fb = med(kn)
    }
    if (fb < 1) fb = 1
    for (i = 1; i <= nfiles; i++) {
      p = files[i]
      w = (p in kw) ? kw[p] : fb
      printf "%s\t%d\n", p, w
    }
  }
' "$tmp/samples" "$tmp/files" >"$tmp/weights"

# Longest-first: heaviest file onto the lightest shard, lowest shard on a tie.
# Round-robin walks the same paths in order, which is what equal weights do.
LC_ALL=C sort -t "$(printf '\t')" -k2,2nr -k1,1 "$tmp/weights" >"$tmp/by-weight"

loads=""
rr=""
i=0
while [ "$i" -lt "$total" ]; do
  loads="$loads 0"
  rr="$rr 0"
  i=$((i + 1))
done
loads="${loads# }"
rr="${rr# }"

# shellcheck disable=SC2086
add_load() {
  _out=""
  _i=0
  for _load in $1; do
    if [ "$_i" -eq "$2" ]; then
      _load=$((_load + $3))
    fi
    _out="$_out $_load"
    _i=$((_i + 1))
  done
  printf '%s\n' "${_out# }"
}

# shellcheck disable=SC2086
lightest() {
  _best=0
  _best_load=""
  _i=0
  for _load in $1; do
    if [ -z "$_best_load" ] || [ "$_load" -lt "$_best_load" ]; then
      _best=$_i
      _best_load=$_load
    fi
    _i=$((_i + 1))
  done
  printf '%s\n' "$_best"
}

: >"$tmp/assigned"
while IFS="$(printf '\t')" read -r path weight; do
  slot="$(lightest "$loads")"
  loads="$(add_load "$loads" "$slot" "$weight")"
  printf '%s\t%s\n' "$((slot + 1))" "$path" >>"$tmp/assigned"
done <"$tmp/by-weight"

idx=0
while IFS="$(printf '\t')" read -r path weight; do
  slot=$((idx % total))
  rr="$(add_load "$rr" "$slot" "$weight")"
  idx=$((idx + 1))
done <"$tmp/weights"

awk -F '\t' -v shard="$shard" '$1 == shard { print $2 }' "$tmp/assigned" \
  | LC_ALL=C sort >"$tmp/selected"

if [ "$mode" = list ]; then
  if [ -s "$tmp/selected" ]; then
    cat "$tmp/selected"
  fi
  exit 0
fi

if [ "$mode" = report ]; then
  count="$(wc -l <"$tmp/files" | tr -d ' ')"
  packed_longest=0
  rr_longest=0
  for load in $loads; do
    if [ "$load" -gt "$packed_longest" ]; then
      packed_longest=$load
    fi
  done
  for load in $rr; do
    if [ "$load" -gt "$rr_longest" ]; then
      rr_longest=$load
    fi
  done
  printf 'platform %s\n' "$platform"
  printf 'files %s\n' "$count"
  printf 'packed_longest %s\n' "$packed_longest"
  printf 'round_robin_longest %s\n' "$rr_longest"
  n=1
  for load in $loads; do
    printf 'packed_shard %s %s\n' "$n" "$load"
    n=$((n + 1))
  done
  n=1
  for load in $rr; do
    printf 'round_robin_shard %s %s\n' "$n" "$load"
    n=$((n + 1))
  done
  while IFS="$(printf '\t')" read -r path weight; do
    printf 'weight %s %s\n' "$path" "$weight"
  done <"$tmp/weights"
  exit 0
fi

count="$(wc -l <"$tmp/selected" | tr -d ' ')"
if [ "$count" -gt 0 ] && ! command -v bats >/dev/null 2>&1; then
  echo "run-shard: bats is not on PATH; install bats-core (brew install bats-core, or apt-get install bats)" >&2
  exit 2
fi
job_start="$(date +%s)"
: >"$tmp/file-times"
: >"$tmp/results"

# run_file <file> <log|->: run one Bats file, its output to the log or straight through.
# Each bats run reads /dev/null, so a test that reads standard input cannot consume the file list.
run_file() {
  local file="$1" log="$2" start end rc=0 dur
  start="$(date +%s)"
  if [ "$log" = - ]; then
    bats "$file" </dev/null || rc=$?
  else
    bats "$file" </dev/null >"$log" 2>&1 || rc=$?
  fi
  end="$(date +%s)"
  dur=$((end - start))
  printf '%s\t%s\t%s\n' "$file" "$dur" "$rc" >>"$tmp/results"
  printf '  %s %ss\n' "$file" "$dur" | tee -a "$tmp/file-times" >&2
  printf '%s\t%s\n' "$file" "$dur" >>"$tmp/observed"
}

log_of() {
  printf '%s/logs/%s.log\n' "$tmp" "$(printf '%s' "$1" | tr '/' '_')"
}

if [ "$count" -gt 0 ] && [ "$jobs" -le 1 ]; then
  while IFS= read -r file; do
    run_file "$file" -
  done <"$tmp/selected"
elif [ "$count" -gt 0 ]; then
  mkdir -p "$tmp/logs" "$tmp/lanes"
  lanes=""
  i=0
  while [ "$i" -lt "$jobs" ]; do
    lanes="$lanes 0"
    : >"$tmp/lanes/$i"
    i=$((i + 1))
  done
  lanes="${lanes# }"
  awk -F '\t' 'NR == FNR { picked[$0] = 1; next } $1 in picked' "$tmp/selected" "$tmp/weights" \
    | LC_ALL=C sort -t "$(printf '\t')" -k2,2nr -k1,1 >"$tmp/selected-weights"
  while IFS="$(printf '\t')" read -r path weight; do
    slot="$(lightest "$lanes")"
    lanes="$(add_load "$lanes" "$slot" "$weight")"
    printf '%s\n' "$path" >>"$tmp/lanes/$slot"
  done <"$tmp/selected-weights"
  for lane in "$tmp/lanes"/*; do
    [ -s "$lane" ] || continue
    (
      while IFS= read -r file; do
        run_file "$file" "$(log_of "$file")"
      done <"$lane"
    ) &
  done
  wait
  while IFS= read -r file; do
    printf '\n=== %s\n' "$file"
    cat "$(log_of "$file")"
  done <"$tmp/selected"
fi

work=0
status=0
tab="$(printf '\t')"
while IFS= read -r file; do
  line="$(awk -F '\t' -v f="$file" '$1 == f { print $2 "\t" $3; exit }' "$tmp/results")"
  if [ -z "$line" ]; then
    echo "run-shard: $file reported no result" >&2
    [ "$status" -ne 0 ] || status=1
    continue
  fi
  dur="${line%%"$tab"*}"
  rc="${line#*"$tab"}"
  work=$((work + dur))
  if [ "$status" -eq 0 ] && [ "$rc" -ne 0 ]; then
    status=$rc
  fi
done <"$tmp/selected"
# The shard's timings join the stored samples once every file has run: a sample written while the
# files run would change the packing that a file running beside it reads.
if [ "$record" != 0 ] && [ -s "$tmp/observed" ]; then
  mkdir -p "$timing_dir/observed"
  cat "$tmp/observed" >>"$timing_dir/observed/${platform}-shard-${shard}.tsv"
fi
job_end="$(date +%s)"
wall=$((job_end - job_start))
summary="shard $shard/$total: $count file(s), platform $platform, work ${work}s, wall ${wall}s"
if [ "$have_before" -eq 1 ]; then
  summary="$summary, before_work ${before_work}s"
fi
summary="$summary, $jobs lane(s)"
echo "$summary" >&2
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    printf '### Shard %s/%s (%s)\n\n' "$shard" "$total" "$platform"
    printf '%s\n\n' "$summary"
    cat "$tmp/file-times"
    printf '\n'
  } >>"$GITHUB_STEP_SUMMARY"
fi
exit "$status"
