"""Scan the Git index so local and pull request checks examine the same files."""

import codecs
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


EMAIL = re.compile(rb"[A-Z0-9_%+.'-]+@([A-Z0-9-]+(?:\.[A-Z0-9-]+)*\.[A-Z]{2,63})\b", re.I)
EXAMPLES = {b"example.com", b"example.net", b"example.org"}
CREDENTIAL_FILES = {
    ".netrc", "_netrc", ".npmrc", ".pypirc", ".git-credentials",
    "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "credentials.json",
    "application_default_credentials.json",
}
BLOCKED_SUFFIXES = {
    ".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx",
    ".mobileprovision", ".ovpn", ".zip", ".7z", ".rar", ".tar", ".gz",
    ".tgz", ".bz2", ".xz", ".docx", ".xlsx", ".pdf", ".sqlite", ".db",
}


def private_address(data):
    for match in EMAIL.finditer(data):
        domain = match[1].lower()
        if domain not in EXAMPLES and not domain.endswith((b".invalid", b".test", b".example")):
            return True
    return False


def display_path(raw):
    if private_address(raw) or re.search(rb"[A-Za-z0-9_-]{32,}", raw):
        return "path SHA-256 prefix " + hashlib.sha256(raw).hexdigest()[:12]
    return ascii(os.fsdecode(raw))


def blocked(path):
    name = path.name.lower()
    env_file = name == ".env" or name.startswith(".env.")
    sensitive_location = path.as_posix().lower().endswith((".aws/credentials", ".docker/config.json", ".kube/config"))
    return (sensitive_location or name in CREDENTIAL_FILES or path.suffix.lower() in BLOCKED_SUFFIXES
            or (env_file and name not in {".env.example", ".env.sample", ".env.template"}))


def main():
    if not shutil.which("gitleaks"):
        raise SystemExit("Install Gitleaks 8.30.1 to run the privacy lint")
    root = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).rstrip("\n")
    os.chdir(root)
    paths = subprocess.check_output(["git", "ls-files", "-z"]).split(b"\0")
    found = False
    with tempfile.TemporaryDirectory() as tmp:
        snapshot = Path(tmp) / "staged"
        snapshot.mkdir()
        subprocess.run(["git", "checkout-index", "--all", f"--prefix={snapshot}/"], check=True)
        for raw in filter(None, paths):
            path = Path(os.fsdecode(raw))
            location = display_path(raw)
            if private_address(raw):
                print(f"personal email in staged filename ({location})")
                found = True
                continue
            if blocked(path):
                print(f"{location}: restricted file type")
                found = True
            source = snapshot / path
            if source.is_symlink():
                if private_address(os.fsencode(os.readlink(source))):
                    print(f"{location}: personal email in link target")
                    found = True
                continue
            if not source.is_file():
                continue
            with source.open("rb") as stream:
                prefix = stream.read(8192)
                stream.seek(0)
                if prefix.startswith((codecs.BOM_UTF16_LE, codecs.BOM_UTF16_BE)):
                    lines = (line.encode("utf-8") for line in codecs.getreader("utf-16")(stream, errors="replace"))
                elif b"\0" in prefix:
                    continue
                else:
                    lines = stream
                for number, line in enumerate(lines, 1):
                    if private_address(line):
                        print(f"{location}:{number}: personal email")
                        found = True

        report = Path(tmp) / "report.json"
        config = Path(__file__).resolve().with_name("privacy-gitleaks.toml")
        result = subprocess.run(
            ["gitleaks", "dir", ".", "--config", str(config), "--redact=100",
             "--no-banner", "--log-level", "error", "--ignore-gitleaks-allow",
             "--gitleaks-ignore-path", tmp, "--report-format", "json",
             "--report-path", str(report), "--exit-code", "19"], cwd=snapshot,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if result.returncode not in (0, 19):
            raise SystemExit(f"Gitleaks could not finish (exit {result.returncode})")
        if result.returncode == 19:
            found = True
            for item in json.loads(report.read_text()):
                path = item["File"]
                location = display_path(os.fsencode(path))
                print(f"{location}:{item['StartLine']}: {item['RuleID']}")
    return int(found)


if __name__ == "__main__":
    raise SystemExit(main())
