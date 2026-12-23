"""Check the versions a release publishes against the ones Release Please records.

Each component has its own version: the plugin's in every host manifest, the core's in
core/version.txt, the app's in app/package.json. The plugin pins the core it runs in
runtime/core-release.tsv, and never a core newer than the released one.

With --plugin-release, for the plugin's release pull request: the plugin must pin the released
core itself, so a plugin release never ships behind a core whose pin is still waiting.
"""

import json
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[1]
PIN = "plugins/nightshift/runtime/core-release.tsv"


def read(path):
    return json.loads((root / path).read_text(encoding="utf-8"))


def parts(version):
    return tuple(int(part) for part in version.split("."))


# The core and the app are released from one pull request, the plugin from its own.
CONFIGS = ("release-please-config.json", "release-please-plugin-config.json")

released = read(".release-please-manifest.json")
packages = {}
for config in CONFIGS:
    for path, package in read(config)["packages"].items():
        if path in packages:
            raise SystemExit(f"{' and '.join(CONFIGS)} both release {path}")
        packages[path] = package
missing = sorted(set(packages) ^ set(released))
if missing:
    raise SystemExit(f"{' and '.join(CONFIGS)} and .release-please-manifest.json disagree on {missing}")

plugin = released["."]
versioned = {
    target["path"] for target in packages["."]["extra-files"]
    if isinstance(target, dict) and target.get("type") == "json"
    and target.get("jsonpath") == "$.version"
}
manifests = sorted(root.glob("plugins/nightshift/.*-plugin/plugin.json"))
if not manifests:
    raise SystemExit("No shipped host manifests found")
for manifest in manifests:
    path = manifest.relative_to(root).as_posix()
    if path not in versioned:
        raise SystemExit(f"{path} is missing from Release Please version targets")
    if read(path).get("version") != plugin:
        raise SystemExit(f"{path} must declare version {plugin}")

core = (root / "core/version.txt").read_text(encoding="utf-8").strip()
if core != released["core"]:
    raise SystemExit(f"core/version.txt says {core}, the release manifest says {released['core']}")
app = read("app/package.json")["version"]
if app != released["app"]:
    raise SystemExit(f"app/package.json says {app}, the release manifest says {released['app']}")

rows = [
    line.split("\t") for line in (root / PIN).read_text(encoding="utf-8").splitlines()
    if line and not line.startswith("#")
]
pinned = [row[1] for row in rows if row[0] == "version" and len(row) == 2]
if len(pinned) != 1:
    raise SystemExit(f"{PIN} must name one version")
if parts(pinned[0]) > parts(core):
    raise SystemExit(f"{PIN} pins core {pinned[0]}, newer than the released core {core}")
if "--plugin-release" in sys.argv[1:] and pinned[0] != core:
    raise SystemExit(
        f"core {core} is released and {PIN} still pins {pinned[0]}: "
        "merge the pull request that pins the new core before releasing the plugin"
    )
if any(row[0] == "asset" for row in rows) and not any(row[0] == "contract" for row in rows):
    raise SystemExit(f"{PIN} pins assets and names no contract")

print(
    f"Verified {len(manifests)} host manifests at {plugin}, core {core} "
    f"(the plugin runs {pinned[0]}), app {app}"
)
