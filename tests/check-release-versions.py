"""Check every shipped host manifest against the version Release Please publishes."""

import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def read(path):
    return json.loads((root / path).read_text(encoding="utf-8"))


version = read(".release-please-manifest.json")["."]
targets = read("release-please-config.json")["packages"]["."]["extra-files"]
versioned = {
    target["path"] for target in targets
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
    if read(path).get("version") != version:
        raise SystemExit(f"{path} must declare version {version}")
print(f"Verified {len(manifests)} host manifests at {version}")
