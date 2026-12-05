#!/usr/bin/env bash
# lib.sh — shared hook helpers. Compatibility entry: source this file.
#
# Modules load in dependency order (no cycles):
#   charsets.sh   the ASCII characters name and id checks accept
#   common.sh     generic shell helpers
#   layout.sh     where each state file sits (state-layout.tsv)
#   paths.sh      workspace / canonical path resolution
#   git.sh        Git inspection and commit-safety
#   rules-read.sh strict-subset reader for rules.json
#   state.sh      runtime files (rules, punch list, schema, retention)
#   records.sh    a record file's header, and the prose after it
#   record-pages.sh pages built from the records
#   policy.sh     the shift-policy resolver (rules, defaults, tonight's snapshot)
#   usage.sh      what a shift cost, read from the records each host already keeps
#   process.sh    process evidence
#   idle.sh       alive-but-idle watchman rule
#   ownership.sh  locks, session, lease, shift fencing
#   file-map.sh   the files an item and a shift changed, drawn at each tick
#   architecture.sh the shift's architecture diagram, snapshotted at each tick
#   evidence-check.sh whether a ticked item's named evidence is present
#   messages.sh   messages between the owner and a running shift
#
# Callers keep sourcing lib.sh. Do not source the modules directly; layout.sh alone needs nothing
# else, and a hook that answers before the library loads may load it on its own.
#
# Source-time contract: NS_STATE_VERSION is set when state.sh loads.
# Call-time globals stay with the functions that set them (NS_LEASE_*, NS_CURRENT_*,
# NS_GIT_PROSP_DIR, GIT_INDEX_FILE, NS_SHIFT_*).

# Resolve modules next to this file, independent of the caller's cwd.
# Pure-bash path: no dirname (hostile PATH). A Windows path has backslashes and
# no slash, so %/* would keep the whole name and every sibling would be sought
# in the current directory. paths.sh is not loaded yet; this is the drive-letter
# conversion ns_msys_path does, which Git Bash can open.
_ns_lib_dir="${BASH_SOURCE[0]//\\//}"
_ns_lib_dir="${_ns_lib_dir%/*}"
[ "$_ns_lib_dir" != "${BASH_SOURCE[0]//\\//}" ] || _ns_lib_dir=.
case "$_ns_lib_dir" in
  [A-Za-z]:/*)
    _ns_lib_drive=$(printf '%s' "${_ns_lib_dir%"${_ns_lib_dir#?}"}" | tr '[:upper:]' '[:lower:]')
    _ns_lib_dir="/${_ns_lib_drive}${_ns_lib_dir#?:}"
    unset _ns_lib_drive
    ;;
esac
# shellcheck source=plugins/nightshift/lib/charsets.sh
. "$_ns_lib_dir/charsets.sh"
# shellcheck source=plugins/nightshift/lib/common.sh
. "$_ns_lib_dir/common.sh"
# shellcheck source=plugins/nightshift/lib/layout.sh
. "$_ns_lib_dir/layout.sh"
# shellcheck source=plugins/nightshift/lib/paths.sh
. "$_ns_lib_dir/paths.sh"
# shellcheck source=plugins/nightshift/lib/git.sh
. "$_ns_lib_dir/git.sh"
# shellcheck source=plugins/nightshift/lib/rules-read.sh
. "$_ns_lib_dir/rules-read.sh"
# shellcheck source=plugins/nightshift/lib/state.sh
. "$_ns_lib_dir/state.sh"
# shellcheck source=plugins/nightshift/lib/records.sh
. "$_ns_lib_dir/records.sh"
# shellcheck source=plugins/nightshift/lib/record-pages.sh
. "$_ns_lib_dir/record-pages.sh"
# shellcheck source=plugins/nightshift/lib/policy.sh
. "$_ns_lib_dir/policy.sh"
# shellcheck source=plugins/nightshift/lib/usage.sh
. "$_ns_lib_dir/usage.sh"
# shellcheck source=plugins/nightshift/lib/budget.sh
. "$_ns_lib_dir/budget.sh"
# shellcheck source=plugins/nightshift/lib/plan-room.sh
. "$_ns_lib_dir/plan-room.sh"
# shellcheck source=plugins/nightshift/lib/process.sh
. "$_ns_lib_dir/process.sh"
# shellcheck source=plugins/nightshift/lib/ownership.sh
. "$_ns_lib_dir/hosts.sh"
# shellcheck source=plugins/nightshift/lib/ownership.sh
. "$_ns_lib_dir/ownership.sh"
# shellcheck source=plugins/nightshift/lib/watchman-install.sh
. "$_ns_lib_dir/watchman-install.sh"
# shellcheck source=plugins/nightshift/lib/idle.sh
. "$_ns_lib_dir/idle.sh"
# shellcheck source=plugins/nightshift/lib/evidence-lifecycle.sh
. "$_ns_lib_dir/evidence-lifecycle.sh"
# shellcheck source=plugins/nightshift/lib/file-map.sh
. "$_ns_lib_dir/file-map.sh"
# shellcheck source=plugins/nightshift/lib/architecture.sh
. "$_ns_lib_dir/architecture.sh"
# shellcheck source=plugins/nightshift/lib/evidence-check.sh
. "$_ns_lib_dir/evidence-check.sh"
# shellcheck source=plugins/nightshift/lib/messages.sh
. "$_ns_lib_dir/messages.sh"
# shellcheck source=plugins/nightshift/lib/custom-worker.sh
. "$_ns_lib_dir/custom-worker.sh"
unset _ns_lib_dir
