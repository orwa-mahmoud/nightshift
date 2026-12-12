# core-release.sh — sourced by runtime/ns and runtime/install-core, with ns_root set to the plugin
# folder: what runtime/core-release.tsv says, the platform name the release publishes cores under,
# and where the per-user store keeps a core. The core reads the same file and computes the same
# folder.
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

# The platform cores are published for, as darwin-arm64 or linux-x64. Status 1 for any other.
ns_platform() {
  case "$(uname -s 2>/dev/null)" in
    Darwin) ns_os=darwin ;;
    Linux) ns_os=linux ;;
    *) return 1 ;;
  esac
  case "$(uname -m 2>/dev/null)" in
    x86_64 | amd64) ns_arch=x64 ;;
    arm64 | aarch64) ns_arch=arm64 ;;
    *) return 1 ;;
  esac
  printf '%s-%s\n' "$ns_os" "$ns_arch"
}

# The per-user store: $XDG_DATA_HOME/nightshift/core, else ~/.local/share/nightshift/core.
ns_store() {
  if [ -n "${XDG_DATA_HOME:-}" ]; then
    printf '%s/nightshift/core\n' "$XDG_DATA_HOME"
  elif [ -n "${HOME:-}" ]; then
    printf '%s/.local/share/nightshift/core\n' "$HOME"
  else
    return 1
  fi
}

# Where the store keeps the core this copy runs. Status 1 when the version, platform or store is
# unknown.
ns_store_core() {
  ns_v="$(ns_release version)" && ns_p="$(ns_platform)" && ns_s="$(ns_store)" || return 1
  printf '%s/%s/%s/ns\n' "$ns_s" "$ns_v" "$ns_p"
}
