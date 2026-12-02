#!/usr/bin/env bash
# scanner-findings.sh summary|annotations <sarif-file> — the findings in a scanner's SARIF report,
# readable wherever the job is: `summary` prints a Markdown table for the job summary, and
# `annotations` prints one GitHub workflow annotation per finding, on its file and line when the
# report names them. Both read the same report, so a failed scan names its rules and files even
# when code scanning cannot receive the upload.
set -euo pipefail

usage() {
  echo "usage: scanner-findings.sh summary|annotations <sarif-file>" >&2
  exit 2
}

[ "$#" -eq 2 ] || usage
mode="$1"
sarif="$2"
case "$mode" in summary | annotations) ;; *) usage ;; esac
[ -f "$sarif" ] || {
  echo "scanner-findings: no report at $sarif; the scanner wrote none" >&2
  exit 1
}

# One object per finding, in report order. A finding without a file or line keeps the field empty.
findings='[.runs[]? | .results[]? | {
  level: (.level // "warning"),
  rule: (.ruleId // "unknown"),
  file: (.locations[0].physicalLocation.artifactLocation.uri // ""),
  line: ((.locations[0].physicalLocation.region.startLine // "") | tostring),
  message: (.message.text // "")
}]'

case "$mode" in
  summary)
    jq -r "$findings"' as $all
      | def cell: gsub("[\r\n]+"; " ") | gsub("\\|"; "\\|");
      "### Scanner findings", "",
      if ($all | length) == 0 then "No findings."
      else
        "| Level | Rule | File | Message |",
        "| --- | --- | --- | --- |",
        ($all[] | "| \(.level | cell) | `\(.rule | cell)` | \(if .file == "" then "—" else "`\(.file | cell)\(if .line == "" then "" else ":\(.line)" end)`" end) | \(.message | cell) |")
      end' "$sarif"
    ;;
  annotations)
    jq -r "$findings"'[]
      | def data: gsub("%"; "%25") | gsub("\r"; "%0D") | gsub("\n"; "%0A");
        def prop: data | gsub(":"; "%3A") | gsub(","; "%2C");
      (if .level == "error" then "error" elif .level == "note" then "notice" else "warning" end) as $kind
      | [if .file == "" then empty else "file=\(.file | prop)" end,
         if .line == "" then empty else "line=\(.line)" end,
         "title=\(.rule | prop)"] as $props
      | "::\($kind) \($props | join(","))::\(.message | data)"' "$sarif"
    ;;
esac
