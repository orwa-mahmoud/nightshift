#!/usr/bin/env bash
# ci-local.sh — run the pull request checks of .github/workflows/ci.yaml on a developer's computer.
#
#   tests/ci-local.sh            every job below, in this order
#   tests/ci-local.sh <job>…     the named jobs
#   tests/ci-local.sh --list     the jobs
#
# On the computer itself (macOS or Linux), from the working tree:
#
#   - privacy: the credential and address lint and its own tests (needs gitleaks)
#   - shellcheck: shell lint, and the core's format and lint
#   - validate: release versions, and the plugin manifests (needs the claude CLI)
#   - host: the core's tests, then the Bats suite; under the system bash on macOS
#   - app: the app's types, lint, tests against the built core, and build
#
# In Linux containers (needs docker), on a copy of the working tree's tracked and untracked
# files, so nothing built in a container lands in the checkout:
#
#   - linux: the core's tests, then the Bats suite
#   - remote-ssh: the watchman across a real SSH disconnect
#   - devcontainer: the same inside the checked-in devcontainer image
#   - packed-install: a release packaged from a static musl core, installed in clean containers
#
# The native Windows jobs run on GitHub only. Receipts are compared with the checked-in ones
# apart from the CPU, which is the computer's own. Exit 0 when every job run passed; the summary
# names each job and its seconds.
set -euo pipefail
cd "$(dirname "$0")/.."

ALL_JOBS="privacy shellcheck validate host app linux remote-ssh devcontainer packed-install"
LINUX_IMAGE=nightshift-ci-linux
DEVCONTAINER_IMAGE=nightshift-ci-devcontainer
MUSL_IMAGE=rust:alpine
# Named volumes keep downloaded crates and compiled dependencies between runs.
CARGO_VOLUMES=(-v nightshift-ci-cargo-registry:/usr/local/cargo/registry)

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "ci-local: $2 needs $1 on PATH" >&2
    return 1
  }
}

core_version() {
  cat core/version.txt
}

container_cpu() {
  case "$(docker info --format '{{.Architecture}}')" in
    aarch64 | arm64) echo arm64 ;;
    x86_64 | amd64) echo x64 ;;
    *)
      echo "ci-local: no core is published for the CPU docker runs" >&2
      return 1
      ;;
  esac
}

# tree_tar — the working tree's tracked and untracked files, as a tar stream. A tracked file
# deleted in the working tree is left out, as it would be from the commit.
tree_tar() {
  git ls-files -co --exclude-standard -z |
    while IFS= read -r -d '' file; do
      if [ -e "$file" ] || [ -L "$file" ]; then
        printf '%s\0' "$file"
      fi
    done |
    COPYFILE_DISABLE=1 tar --no-xattrs --null -cf - -T -
}

# A shell prelude for a container: standard input unpacked into /checkout/nightshift as a
# one-commit repository, as a runner's checkout is.
UNPACK='set -eu
mkdir -p /checkout/nightshift
cd /checkout/nightshift
tar -xf -
git init -q .
git add -A
git -c user.name=ci -c user.email=ci@example.invalid commit -qm tree
'

# compare_receipt <checked-in> <observed> — equal apart from the CPU.
compare_receipt() {
  diff <(jq -S 'del(.architecture)' "$1") <(jq -S 'del(.architecture)' "$2")
}

linux_image() {
  need docker "$1"
  docker build --quiet --tag "$LINUX_IMAGE" tests/ci-local >/dev/null
}

# musl_core <folder> — a static dev-profile core for the containers' CPU at <folder>/ns, reporting
# the core's own version.
musl_core() {
  local out="$1"
  mkdir -p "$out"
  tree_tar | docker run --rm -i "${CARGO_VOLUMES[@]}" \
    -v nightshift-ci-musl-rustup:/usr/local/rustup \
    -v nightshift-ci-musl-target:/checkout/nightshift/core/target \
    -v "$out":/out -e NIGHTSHIFT_CORE_VERSION="$(core_version)" "$MUSL_IMAGE" \
    sh -c 'set -eu
      mkdir -p /checkout/nightshift
      cd /checkout/nightshift
      tar -xf -
      cargo build --locked --manifest-path core/Cargo.toml
      cp core/target/debug/ns /out/ns'
}

job_privacy() {
  need gitleaks privacy
  python3 tests/lint-privacy.py
  python3 tests/test-privacy-lint.py
}

job_shellcheck() {
  need shellcheck shellcheck
  tests/lint-shell.sh
  (cd core && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings)
}

job_validate() {
  need claude validate
  need node validate
  python3 tests/check-release-versions.py
  node app/tools/check-screens-line.ts
  claude plugin validate . --strict
}

job_host() {
  need bats host
  cargo build --locked --manifest-path core/Cargo.toml
  python3 tests/core-tests.py
  local jobs
  jobs="$(getconf _NPROCESSORS_ONLN)"
  if [ "$(uname -s)" = Darwin ]; then
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin" \
      NIGHTSHIFT_SHARD_JOBS="$jobs" NIGHTSHIFT_SHARD_RECORD=0 tests/run-shard.sh 1 1
  else
    NIGHTSHIFT_SHARD_JOBS="$jobs" NIGHTSHIFT_SHARD_RECORD=0 tests/run-shard.sh 1 1
  fi
}

job_app() {
  need npm app
  cargo build --locked --manifest-path core/Cargo.toml
  (cd app && npm ci --no-audit --no-fund && npm run typecheck && npm run lint && npx vitest run && npm run build)
}

job_linux() {
  linux_image linux
  tree_tar | docker run --rm -i "${CARGO_VOLUMES[@]}" \
    -v nightshift-ci-linux-rustup:/usr/local/rustup \
    -v nightshift-ci-linux-target:/checkout/nightshift/core/target "$LINUX_IMAGE" \
    bash -c "$UNPACK"'
      (cd core && cargo test --workspace --locked)
      NIGHTSHIFT_SHARD_JOBS="$(getconf _NPROCESSORS_ONLN)" NIGHTSHIFT_SHARD_RECORD=0 tests/run-shard.sh 1 1'
}

job_remote_ssh() {
  linux_image remote-ssh
  local out
  out="$(mktemp -d "${TMPDIR:-/tmp}/ns-ci-ssh.XXXXXX")"
  # shellcheck disable=SC2064
  trap "rm -rf '$out'" EXIT
  tree_tar | docker run --rm -i "${CARGO_VOLUMES[@]}" \
    -v nightshift-ci-linux-rustup:/usr/local/rustup \
    -v nightshift-ci-linux-target:/checkout/nightshift/core/target -v "$out":/out "$LINUX_IMAGE" \
    bash -c "$UNPACK"'
      cargo build --locked --manifest-path core/Cargo.toml
      install -d -m 700 "$HOME/.ssh"
      ssh-keygen -q -t ed25519 -N "" -f "$HOME/.ssh/id_ed25519"
      cp "$HOME/.ssh/id_ed25519.pub" "$HOME/.ssh/authorized_keys"
      chmod 600 "$HOME/.ssh/authorized_keys"
      service ssh start >/dev/null
      ssh-keyscan -H 127.0.0.1 >>"$HOME/.ssh/known_hosts" 2>/dev/null
      bash tests/environments/run-remote-ssh.sh "$(id -un)@127.0.0.1" /checkout/nightshift >/out/remote-ssh-linux.json'
  compare_receipt tests/environments/receipts/remote-ssh-linux.json "$out/remote-ssh-linux.json"
}

job_devcontainer() {
  need docker devcontainer
  local out container fixture
  out="$(mktemp -d "${TMPDIR:-/tmp}/ns-ci-devcontainer.XXXXXX")"
  # shellcheck disable=SC2064
  trap "rm -rf '$out'" EXIT
  musl_core "$out/core"
  docker build --quiet --tag "$DEVCONTAINER_IMAGE" tests/environments/devcontainer >/dev/null
  container="$(docker run --detach "$DEVCONTAINER_IMAGE" sleep 600)"
  # shellcheck disable=SC2064
  trap "docker rm --force '$container' >/dev/null 2>&1 || true; rm -rf '$out'" EXIT
  dc_exec() { docker exec -i --user vscode --workdir /workspaces/nightshift "$container" "$@"; }
  docker exec --user root "$container" install -d -o vscode -g vscode /workspaces/nightshift
  tree_tar | dc_exec tar -xf - -C /workspaces/nightshift
  dc_exec install -D -m 755 /dev/stdin /workspaces/nightshift/core/target/debug/ns <"$out/core/ns"
  fixture="$(dc_exec mktemp -d /tmp/nightshift-environment.XXXXXX </dev/null)"
  dc_exec bash tests/environments/probe.sh devcontainer /workspaces/nightshift </dev/null >"$out/base.json"
  dc_exec bash tests/environments/disconnect-watchman.sh start /workspaces/nightshift "$fixture" </dev/null
  dc_exec bash tests/environments/disconnect-watchman.sh verify /workspaces/nightshift "$fixture" </dev/null
  dc_exec bash tests/environments/disconnect-watchman.sh cleanup /workspaces/nightshift "$fixture" </dev/null
  jq '.checks.transportDisconnect = "pass"' "$out/base.json" >"$out/devcontainer-linux.json"
  compare_receipt tests/environments/receipts/devcontainer-linux.json "$out/devcontainer-linux.json"
}

job_packed_install() {
  need docker packed-install
  need npm packed-install
  local out cpu
  out="$(mktemp -d "${TMPDIR:-/tmp}/ns-ci-packed.XXXXXX")"
  # shellcheck disable=SC2064
  trap "rm -rf '$out'" EXIT
  cpu="$(container_cpu)"
  musl_core "$out/core"
  mv "$out/core/ns" "$out/core/ns-linux-$cpu"
  (cd app && npm ci --no-audit --no-fund && npm run build)
  node app/tools/package.ts --out "$out/release" --pin --core "linux-$cpu=$out/core/ns-linux-$cpu"
  tests/packed-install.sh "$out/release"
}

if [ "${1:-}" = --list ]; then
  # shellcheck disable=SC2086
  printf '%s\n' $ALL_JOBS
  exit 0
fi
if [ "$#" -eq 0 ]; then
  # shellcheck disable=SC2086
  set -- $ALL_JOBS
fi
for job in "$@"; do
  case " $ALL_JOBS " in
    *" $job "*) ;;
    *)
      echo "ci-local: no job named '$job'; the jobs are: $ALL_JOBS" >&2
      exit 2
      ;;
  esac
done

failed=""
summary=""
for job in "$@"; do
  printf '\n=== %s\n' "$job"
  start="$(date +%s)"
  # The job runs in its own shell, outside any condition, so it stops at its first failing command.
  set +e
  (
    set -e
    "job_$(printf '%s' "$job" | tr '-' '_')"
  )
  rc=$?
  set -e
  took=$(($(date +%s) - start))
  if [ "$rc" -eq 0 ]; then
    summary="$summary$(printf '\n  ok    %-15s %ss' "$job" "$took")"
  else
    summary="$summary$(printf '\n  FAIL  %-15s %ss (exit %s)' "$job" "$took" "$rc")"
    failed="$failed $job"
  fi
done

printf '\nci-local:%s\n' "$summary"
if [ -n "$failed" ]; then
  echo "ci-local: failed:$failed" >&2
  exit 1
fi
