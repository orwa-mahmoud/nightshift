#!/usr/bin/env bash
# Assemble a local Antigravity plugin from the shared Nightshift runtime.
set -eu

if [ "$#" -ne 1 ]; then
  printf 'Usage: %s <new plugin directory>\n' "$0" >&2
  exit 2
fi

source_dir="$(cd -P "$(dirname "$0")" && pwd)"
repository="$(cd -P "$source_dir/../.." && pwd)"
shared="$repository/plugins/nightshift"
output="$1"
version="$(jq -er '.version | select(type == "string" and length > 0)' "$shared/.claude-plugin/plugin.json")"
mkdir -- "$output"
jq --arg version "$version" '.version = $version' "$source_dir/plugin.json" >"$output/plugin.json"
cp -R "$source_dir/README.md" "$source_dir/skills" "$output/"
cp -R "$source_dir/hooks.json" "$source_dir/scripts" "$output/"
cp -R "$repository/LICENSE" "$shared/config" "$shared/lib" "$shared/runtime" "$output/"
mkdir -p "$output/assets" "$output/hooks" "$output/skills/nightshift"
cp "$shared/assets/nightshift-logo.png" "$output/assets/"
cp -R "$shared/hooks/shared" "$output/hooks/"
cp -R "$shared/skills/nightshift/references" "$output/skills/nightshift/"
cp "$source_dir/punch-list.md" "$output/skills/nightshift/references/templates/punch-list.md"
chmod +x "$output/scripts/ns-agy"
printf '%s\n' "$(cd -P "$output" && pwd)"
