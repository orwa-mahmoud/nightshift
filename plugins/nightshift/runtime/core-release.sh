# core-release.sh — sourced by runtime/ns, runtime/install-core and runtime/install-ui, with ns_root
# set to the plugin folder: what runtime/core-release.tsv says, the platform name the release
# publishes cores under, where a copy keeps its core, where the per-user stores are, and the
# SHA-256 of a file. The core reads the same files and computes the same folders.
# shellcheck shell=sh
: "${ns_root:?core-release.sh needs ns_root set to the plugin folder}"

# ns_release version|source — that row's value. ns_release asset <platform> — the asset's file
# name and SHA-256, tab-separated. Status 1 when the manifest has no such row.
ns_release() {
  ns_tab="$(printf '\t')"
  while IFS="$ns_tab" read -r ns_kind ns_a ns_b ns_c || [ -n "$ns_kind" ]; do
    case "$ns_kind" in
      '' | '#'*) continue ;;
    esac
    [ "$ns_kind" = "$1" ] || continue
    if [ "$1" != asset ]; then
      printf '%s\n' "$ns_a"
      return 0
    fi
    if [ "$ns_a" = "${2:-}" ]; then
      printf '%s\t%s\n' "$ns_b" "$ns_c"
      return 0
    fi
  done <"$ns_root/runtime/core-release.tsv"
  return 1
}

# The platform cores are published for, as darwin-arm64 or linux-x64. Status 1 for any other. It is
# the computer's own: an Intel program that Apple silicon translates, such as an old Node, is told
# x86_64, while the agents' hooks run natively and look for the arm64 core.
ns_platform() {
  case "$(uname -s 2>/dev/null)" in
    Darwin) ns_os=darwin ;;
    Linux) ns_os=linux ;;
    *) return 1 ;;
  esac
  case "$(uname -m 2>/dev/null)" in
    x86_64 | amd64)
      ns_arch=x64
      [ "$ns_os" != darwin ] || [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" != 1 ] || ns_arch=arm64
      ;;
    arm64 | aarch64) ns_arch=arm64 ;;
    *) return 1 ;;
  esac
  printf '%s-%s\n' "$ns_os" "$ns_arch"
}

# The npm package that brings the core this copy runs. It carries the plugin's own version, so a copy
# that is not the newest names the release it came with; `latest` when no manifest states a version.
ns_core_package() {
  for ns_manifest in "$ns_root"/.*-plugin/plugin.json; do
    [ -f "$ns_manifest" ] || continue
    while IFS= read -r ns_line || [ -n "$ns_line" ]; do
      case "$ns_line" in
        *'"version"'*:*'"'*'"'*)
          ns_v="${ns_line#*\"version\"*:*\"}"
          printf 'nightshift-agents@%s\n' "${ns_v%%\"*}"
          return
          ;;
      esac
    done <"$ns_manifest"
  done
  printf 'nightshift-agents@latest\n'
}

# What a person does about a core that is not installed.
ns_core_repair() {
  printf 'install it in a terminal with npx %s, or as the Install section of %s says' "$(ns_core_package)" "$ns_root/README.md"
}

# The per-user folder Nightshift keeps what it installs in: $XDG_DATA_HOME/nightshift, else
# ~/.local/share/nightshift. Status 1 when neither is set.
ns_data() {
  if [ -n "${XDG_DATA_HOME:-}" ]; then
    printf '%s/nightshift\n' "$XDG_DATA_HOME"
  elif [ -n "${HOME:-}" ]; then
    printf '%s/.local/share/nightshift\n' "$HOME"
  else
    return 1
  fi
}

# The per-user store of cores.
ns_store() {
  ns_d="$(ns_data)" || return 1
  printf '%s/core\n' "$ns_d"
}

# The per-user store of the app's screens, one folder per version.
ns_ui_store() {
  ns_d="$(ns_data)" || return 1
  printf '%s/ui\n' "$ns_d"
}

# The core this copy keeps where runtime/core-locations says, first match wins; the core reads the
# same list. Status 1 when the copy holds none.
ns_listed_core() {
  while IFS= read -r ns_rel || [ -n "$ns_rel" ]; do
    case "$ns_rel" in '' | '#'*) continue ;; esac
    if [ -f "$ns_root/$ns_rel" ] && [ -x "$ns_root/$ns_rel" ]; then
      printf '%s\n' "$ns_root/$ns_rel"
      return 0
    fi
  done <"$ns_root/runtime/core-locations"
  return 1
}

# ns_sha256 <file> — the file's SHA-256 as lowercase hex. Status 1 when none of sha256sum, shasum
# and openssl is installed, or the file cannot be read.
ns_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    ns_sum="$(sha256sum "$1")"
  elif command -v shasum >/dev/null 2>&1; then
    ns_sum="$(shasum -a 256 "$1")"
  elif command -v openssl >/dev/null 2>&1; then
    ns_sum="$(openssl dgst -sha256 -r "$1")"
  else
    return 1
  fi || return 1
  printf '%s\n' "${ns_sum%% *}"
}

# Where the store keeps the core this copy runs. Status 1 when the version, platform or store is
# unknown.
ns_store_core() {
  ns_v="$(ns_release version)" && ns_p="$(ns_platform)" && ns_s="$(ns_store)" || return 1
  printf '%s/%s/%s/ns\n' "$ns_s" "$ns_v" "$ns_p"
}
