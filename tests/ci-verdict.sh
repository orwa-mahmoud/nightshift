#!/usr/bin/env bash
# The verdict of a pull request's checks, for the one check main requires. Standard input is the
# workflow's `needs` context as JSON: each job's name and its result.
#
# Exit 0 when the change classification succeeded and every job passed or was skipped; a job is
# skipped only for a path class the pull request does not touch. Exit 1 otherwise, naming each
# job that failed or was cancelled. Without a successful classification nothing was decided, so a
# run of skipped jobs is not a pass.
set -euo pipefail

results="$(cat)"
printf '%s' "$results" | jq -e 'type == "object" and length > 0 and all(.[]; .result | type == "string")' >/dev/null || {
  echo "ci-verdict: standard input is not the jobs and their results" >&2
  exit 1
}
printf '%s' "$results" | jq -r 'to_entries[] | "\(.key): \(.value.result)"'

classification="$(printf '%s' "$results" | jq -r '.changes.result // "missing"')"
if [ "$classification" != success ]; then
  echo "ci-verdict: the change classification is $classification, so no job's skip can be trusted" >&2
  exit 1
fi
bad="$(printf '%s' "$results" | jq -r '[to_entries[] | select(.value.result != "success" and .value.result != "skipped") | "\(.key) (\(.value.result))"] | join(", ")')"
if [ -n "$bad" ]; then
  echo "ci-verdict: not passed: $bad" >&2
  exit 1
fi
