#!/usr/bin/env bash
# Classify a pull request's changed paths. One path per line on standard input.
# Prints each class as true or false, for the workflow to read:
#
#   suite     the core's tests and the process tests on Linux, macOS and native Windows
#   lint      shell lint, and the core's format and lint
#   validate  the plugin and marketplace manifests
#   docs      the docs contract
#   prose     the skills contract
#   app       the app's types, lint, tests and build
#   package   a packaged release installed in clean containers
#
# No paths is an incomplete classification: exit 1 and print nothing.
set -euo pipefail

suite=false
lint=false
validate=false
docs=false
prose=false
app=false
package=false
count=0

while IFS= read -r path || [ -n "$path" ]; do
  [ -n "$path" ] || continue
  count=$((count + 1))
  case "$path" in
    *.sh) lint=true ;;
  esac
  case "$path" in
    CHANGELOG.md | */CHANGELOG.md | .release-please-manifest.json | release-please-config.json | release-please-plugin-config.json | .claude-plugin/marketplace.json | .agents/plugins/marketplace.json | .cursor-plugin/marketplace.json)
      validate=true
      ;;
    plugins/nightshift/.*-plugin/plugin.json)
      validate=true
      ;;
    # What a release writes: a version, and the files the plugin runs with their digests. The code
    # behind them is in main already, tested; these are checked against each other and installed.
    core/version.txt | app/version | plugins/nightshift/runtime/core-release.tsv | plugins/nightshift/runtime/ui-release.tsv)
      validate=true
      package=true
      ;;
    plugins/nightshift/skills/nightshift/references/templates/*)
      suite=true
      validate=true
      app=true
      package=true
      ;;
    plugins/*)
      case "$path" in
        *.md) prose=true ;;
        *)
          suite=true
          app=true
          package=true
          ;;
      esac
      validate=true
      ;;
    tests/packed-install.sh | tests/packed-install/*)
      package=true
      ;;
    tests/* | evals/* | .claude-plugin/* | .agents/* | .cursor-plugin/*)
      suite=true
      validate=true
      ;;
    core/* | rust-toolchain.toml)
      suite=true
      lint=true
      app=true
      package=true
      ;;
    app/README.md)
      docs=true
      ;;
    # The core compiles the contracts in and replays the fixtures in its own tests.
    app/contracts/* | app/fixtures/*)
      suite=true
      app=true
      package=true
      ;;
    app/*)
      app=true
      package=true
      ;;
    .github/workflows/ci.yaml | .github/workflows/build-core.yaml | .github/core-targets.json | .github/actions/*)
      suite=true
      lint=true
      validate=true
      app=true
      package=true
      ;;
    .github/workflows/*)
      lint=true
      ;;
    README.md | CONTRIBUTING.md | SECURITY.md | docs/* | examples/* | .github/ISSUE_TEMPLATE/* | .github/PULL_REQUEST_TEMPLATE.md)
      docs=true
      ;;
    *)
      suite=true
      app=true
      package=true
      ;;
  esac
done

if [ "$count" -eq 0 ]; then
  echo "ci-paths: no changed paths were classified" >&2
  exit 1
fi

printf 'suite=%s\n' "$suite"
printf 'lint=%s\n' "$lint"
printf 'validate=%s\n' "$validate"
printf 'docs=%s\n' "$docs"
printf 'prose=%s\n' "$prose"
printf 'app=%s\n' "$app"
printf 'package=%s\n' "$package"
