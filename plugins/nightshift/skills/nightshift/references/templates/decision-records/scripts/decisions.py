#!/usr/bin/env python3
"""Query and check the decision records in docs/decisions/.

    decisions.py index [module ...]     list records (accepted first)
    decisions.py affects <path> ...     records governing these repo paths
    decisions.py validate               check every record is well formed
    decisions.py check-pr --base REF    fail if a PR needs a record and has none

Runs on Python 3.9 or later with nothing to install, from anywhere inside the repo.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DECISIONS = ROOT / "docs" / "decisions"
TYPES = {"adr", "feature-log"}
STATUSES = {"proposed", "accepted", "superseded"}
REQUIRED = ("type", "title", "status", "date", "affects")
STATUS_ORDER = {"accepted": 0, "proposed": 1, "superseded": 2}
NO_CHANGE = re.compile(r"-\s*\[[xX]\]\s*No decision change")

# The part of YAML that frontmatter and config.yml use: `field: value` lines, and lists written one
# item to a line or as [a, b]. Everything else is refused by line, never guessed at.
ONE_VALUE = {"type", "title", "status", "date", "owner", "supersedes"}
LISTS = {"affects", "relates_to", "evidence", "watched_paths"}
PLAIN_LISTS = LISTS - {"evidence"}  # its items may be pairs, such as `pr: 87`
FIELD = re.compile(r"([A-Za-z_][\w-]*):(?:\s+(.*))?")
PAIR = re.compile(r"(\w[^:#]*):(?:\s+(.*))?")
QUOTED = r"""(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')"""
COMMENT = r"(?:\s+#.*)?"


class Unreadable(Exception):
    """Text this script cannot read: the line, counted from 1, and what to do about it."""

    def __init__(self, line: int, why: str):
        super().__init__(why)
        self.line = line


def read_value(text: str, line: int) -> str | None:
    """One value, quoted or plain, without the comment after it. None when there is none."""
    if text[:1] in ("'", '"'):
        quoted = re.fullmatch(f"({QUOTED}){COMMENT}", text)
        if not quoted:
            raise Unreadable(line, "close the quote, and leave nothing after it")
        if text[0] == "'":
            return quoted[1][1:-1].replace("''", "'")
        try:
            return json.loads(quoted[1], strict=False)
        except ValueError:
            raise Unreadable(line, "use single quotes around a value that holds a backslash") from None
    value = re.split(r"(?:^|\s)#", text, maxsplit=1)[0].strip()
    if value in ("", "~", "null"):
        return None
    if value[0] in "[]{}&*!|>%@`," or re.match(r"[-?](\s|$)", value) or re.search(r":(\s|$)", value):
        raise Unreadable(line, f"write the value on this line, in quotes: {value}")
    return value


def read_inline_list(text: str, line: int) -> list[str]:
    """[a, "b, c"], on one line."""
    inline = re.fullmatch(rf"\[((?:{QUOTED}|[^\]\"'])*)\]{COMMENT}", text)
    if not inline:
        raise Unreadable(line, "write the list as [a, b] on this line, or one `- item` to a line")
    items = re.findall(rf"(?:{QUOTED}|[^,])+", inline[1])
    return [value for value in (read_value(item.strip(), line) for item in items) if value is not None]


def read_fields(lines: list[str], first: int) -> dict:
    """The fields these lines hold. `first` is the number of the first line in its file."""
    fields: dict = {}
    name, dash = None, None  # the field a list may follow, and the column its items start in
    for number, raw in enumerate(lines, first):
        text = raw.strip()
        if not text or text.startswith("#"):
            continue
        column = len(raw) - len(raw.lstrip())
        if "\t" in raw[:column]:
            raise Unreadable(number, "indent with spaces, not with a tab")
        item = re.fullmatch(r"-(?:\s+(.*))?", text)
        if item:
            if name is None or name in ONE_VALUE:
                raise Unreadable(number, "a list item stands where no list can")
            if dash is None:
                dash, fields[name] = column, []
            elif column != dash:
                raise Unreadable(number, "line this item up with the ones above it")
            pair = PAIR.fullmatch(item[1] or "")
            if pair and name in PLAIN_LISTS:
                raise Unreadable(number, f"'{name}' takes plain values: {text}")
            value = {pair[1]: read_value(pair[2] or "", number)} if pair else read_value(item[1] or "", number)
            if value is None:
                raise Unreadable(number, "this list item is empty")
            fields[name].append(value)
        elif column:
            # A second `key: value` of the item above it.
            pair = PAIR.fullmatch(text)
            if dash is None or column <= dash or not pair or not isinstance(fields[name][-1], dict):
                raise Unreadable(number, "start a field at the start of its line, and keep a value on one line")
            fields[name][-1][pair[1]] = read_value(pair[2] or "", number)
        else:
            field = FIELD.fullmatch(text)
            if not field:
                raise Unreadable(number, f"expected `field: value`: {text}")
            if field[1] in fields:
                raise Unreadable(number, f"'{field[1]}' is already set above")
            name, dash, rest = field[1], None, field[2] or ""
            if rest.startswith("[") and name not in ONE_VALUE:
                value = read_inline_list(rest, number)
            else:
                value = read_value(rest, number)
            fields[name] = [value] if isinstance(value, str) and name in LISTS else value
            if rest and not rest.startswith("#"):
                name = None  # its value stands on this line, so no list follows
    return fields


def read_lines(path: Path) -> list[str]:
    data = path.read_bytes()
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise Unreadable(data.count(b"\n", 0, exc.start) + 1, "save the file as UTF-8") from None
    return text.replace("\r\n", "\n").split("\n")


def read_record(path: Path) -> dict:
    """A record's frontmatter, with the text below it as its body."""
    lines = read_lines(path)
    if lines[0].rstrip() != "---":
        raise Unreadable(1, "missing frontmatter")
    end = next((i for i, line in enumerate(lines[1:], 1) if line.rstrip() == "---"), None)
    if end is None:
        raise Unreadable(1, "the frontmatter has no closing ---")
    return {**read_fields(lines[1:end], 2), "body": "\n".join(lines[end + 1:])}


def load_records() -> tuple[list[dict], list[str]]:
    """Return (records, errors). A record is its frontmatter plus id and body."""
    records, errors = [], []
    for path in sorted(DECISIONS.rglob("*.md")):
        rel = path.relative_to(DECISIONS)
        if rel.parts[0].startswith("_") or len(rel.parts) < 2:
            continue  # templates and the top-level README
        try:
            meta = read_record(path)
        except Unreadable as exc:
            errors.append(f"{rel.as_posix()}:{exc.line}: {exc}")
            continue
        meta["id"] = rel.with_suffix("").as_posix()
        meta["module"] = rel.parts[0]
        meta["affects"] = meta.get("affects") or []
        records.append(meta)
    return records, errors


def governs(prefix: str, target: str) -> bool:
    """True if a record path and a queried path overlap in either direction."""
    a, b = prefix.rstrip("/"), target.rstrip("/")
    return a == b or b.startswith(a + "/") or a.startswith(b + "/")


def print_table(records: list[dict]) -> None:
    records = sorted(records, key=lambda r: (r["module"], STATUS_ORDER.get(r.get("status"), 9), r["id"]))
    for r in records:
        extra = f" | supersedes {r['supersedes']}" if r.get("supersedes") else ""
        print(f"{r['id']} | {r.get('type')} | {r.get('status')} | {r.get('title')}{extra}")
    if not records:
        print("(no records)")


def cmd_index(args) -> int:
    records, _ = load_records()
    if args.modules:
        records = [r for r in records if r["module"] in args.modules]
    if not args.all:
        records = [r for r in records if r.get("status") != "superseded"]
    print_table(records)
    return 0


def cmd_affects(args) -> int:
    records, _ = load_records()
    paths = []
    for p in args.paths:
        resolved = (Path.cwd() / p).resolve()
        try:
            paths.append(resolved.relative_to(ROOT).as_posix())
        except ValueError:
            paths.append(p)
    hits = [
        r for r in records
        if r.get("status") in ("accepted", "proposed")
        and any(governs(a, p) for a in r["affects"] for p in paths)
    ]
    print_table(hits)
    return 0


def validate(records: list[dict], errors: list[str]) -> tuple[list[str], list[str]]:
    warnings = []
    ids = {r["id"] for r in records}
    # A proposal replaces nothing until it is accepted.
    superseded_by = {
        r["supersedes"]: r["id"] for r in records
        if r.get("supersedes") and r.get("status") in ("accepted", "superseded")
    }
    for r in records:
        rid = r["id"]
        for field in REQUIRED:
            if not r.get(field):
                errors.append(f"{rid}: missing '{field}'")
        if r.get("type") and r["type"] not in TYPES:
            errors.append(f"{rid}: type must be one of {sorted(TYPES)}")
        if r.get("status") and r["status"] not in STATUSES:
            errors.append(f"{rid}: status must be one of {sorted(STATUSES)}")
        refs = [r["supersedes"]] if r.get("supersedes") else []
        refs += r.get("relates_to") or []
        for ref in refs:
            if ref not in ids:
                errors.append(f"{rid}: references unknown record '{ref}'")
        if rid in superseded_by and r.get("status") != "superseded":
            errors.append(f"{rid}: superseded by {superseded_by[rid]} but status is '{r.get('status')}'")
        if r.get("type") == "feature-log":
            for heading in ("## Current state", "## Changelog"):
                if heading not in r["body"]:
                    errors.append(f"{rid}: missing section '{heading}'")
        if r.get("status") == "accepted":
            for a in r["affects"]:
                if not (ROOT / a).exists():
                    warnings.append(f"{rid}: affects '{a}', which no longer exists (stale record?)")
    return errors, warnings


def cmd_validate(args) -> int:
    records, errors = load_records()
    errors, warnings = validate(records, errors)
    for w in warnings:
        print(f"warning: {w}")
    for e in errors:
        print(f"error: {e}")
    print(f"{len(records)} records, {len(errors)} errors, {len(warnings)} warnings")
    return 1 if errors else 0


def cmd_check_pr(args) -> int:
    try:
        config = read_fields(read_lines(DECISIONS / "config.yml"), 1)
    except Unreadable as exc:
        print(f"error: docs/decisions/config.yml:{exc.line}: {exc}")
        return 1
    watched = config.get("watched_paths") or []
    since_base = args.base + "...HEAD"
    # -z, or git quotes a path that is not plain ASCII and it matches nothing.
    diff = subprocess.run(
        ["git", "diff", "--name-only", "-z", since_base],
        cwd=ROOT, stdout=subprocess.PIPE, encoding="utf-8", errors="replace",
    )
    if diff.returncode:
        return 1  # git has said why
    changed = [path for path in diff.stdout.split("\0") if path]
    touched = [f for f in changed if any(governs(w, f) for w in watched)]
    if not touched:
        print("No watched paths changed; no decision record needed.")
        return 0
    record_changed = [
        f for f in changed
        if f.startswith("docs/decisions/") and f.endswith(".md")
        and "/_templates/" not in f and f != "docs/decisions/README.md"
    ]
    records, _ = load_records()
    governing = {
        f"docs/decisions/{r['id']}.md" for r in records
        if any(governs(a, f) for a in r["affects"] for f in touched)
    }
    counted = [f for f in record_changed if f in governing]
    if counted:
        print("Decision record updated: " + ", ".join(counted))
        return 0
    if NO_CHANGE.search(os.environ.get("PR_BODY", "")):
        print("PR declares no decision change.")
        return 0
    print("This PR changes watched paths:")
    for f in touched[:10]:
        print(f"  {f}")
    if record_changed:
        print("The records it changes govern none of them: " + ", ".join(record_changed))
    print("Add or update a record in docs/decisions/, or tick 'No decision change' in the PR description.")
    return 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("index", help="list records")
    p.add_argument("modules", nargs="*")
    p.add_argument("--all", action="store_true", help="include superseded records")
    p.set_defaults(func=cmd_index)

    p = sub.add_parser("affects", help="accepted and proposed records governing the given paths")
    p.add_argument("paths", nargs="+")
    p.set_defaults(func=cmd_affects)

    p = sub.add_parser("validate", help="check all records")
    p.set_defaults(func=cmd_validate)

    p = sub.add_parser("check-pr", help="require a decision reference for watched paths")
    p.add_argument("--base", required=True, help="git ref to diff against, e.g. origin/main")
    p.set_defaults(func=cmd_check_pr)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
