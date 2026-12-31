#!/usr/bin/env python3
"""Run the core's Rust tests, or one machine's share of them.

  core-tests.py                  every test
  core-tests.py 2/4              the second of four shares
  core-tests.py [2/4] --list     the tests of it, and run none
  core-tests.py [2/4] --record FILE
                                 write how long each took, for tests/shard-timings/core-<system>.tsv
  core-tests.py --pack FILE      compile the tests, write their programs to an archive, and run none
  core-tests.py --packed FILE [2/4]
                                 run the programs of that archive, and compile nothing

Every test is a process of its own, several at once, the longest first. The shares take about the
same time each, by the seconds in tests/shard-timings/core-<system>.tsv, which leaves out the quick
ones. Together the shares hold every test once: each machine has the same tests and deals them out the
same way.

A test program holds the path of the checkout it was compiled in, so an archive serves the checkouts at
that same path, on the same system, of the same commit.

Many tests wait for a process they started, so more of them run at once than there are processors.
NIGHTSHIFT_CORE_TEST_JOBS names another number.

Exit 0 when every test passed, 1 when one failed, 2 for a share that cannot be dealt.
"""

import argparse
import concurrent.futures
import json
import os
import subprocess
import sys
import tarfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT / "core"
SYSTEM = {"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux")
TIMINGS = Path(__file__).resolve().parent / "shard-timings" / f"core-{SYSTEM}.tsv"
JOBS_PER_PROCESSOR = 2
# A test quicker than this is left out of the timings, and one they do not name counts as this.
QUICK_SECONDS = 0.5
# A test that takes this long hangs.
LIMIT_SECONDS = 600
# The variables a shift gives the agent that works it, and the starts of the ones an agent's program sets.
SHIFT_NAMES = {
    "NIGHTSHIFT_APP_UI_ROOT",
    "NIGHTSHIFT_BUILDER_INDEX",
    "NIGHTSHIFT_HOST",
    "NIGHTSHIFT_LEASE_GENERATION",
    "NIGHTSHIFT_LEASE_NONCE",
    "NIGHTSHIFT_PLUGIN_ROOT",
    "NIGHTSHIFT_PROJECT_DIR",
    "NIGHTSHIFT_REVIVAL",
    "NIGHTSHIFT_SHIFT",
    "NIGHTSHIFT_WORKER_EFFORT",
    "NIGHTSHIFT_WORKER_MODEL",
}
AGENT_NAMES = ("CLAUDE", "CODEX_", "CURSOR_")
SLOWEST_SHOWN = 10
# The file of an archive that lists its test programs, beside the programs themselves.
PACKED_LIST = "core/target/test-programs.json"


def compiled():
    """Compile the workspace and its tests: what Cargo says of each program it made."""
    command = ["cargo", "test", "--workspace", "--locked", "--no-run", "--message-format=json-render-diagnostics"]
    with subprocess.Popen(command, cwd=CORE, stdout=subprocess.PIPE, text=True, encoding="utf-8") as cargo:
        said = [json.loads(line) for line in cargo.stdout if line.startswith("{")]
    if cargo.returncode != 0:
        sys.exit(cargo.returncode)
    return [one for one in said if one["reason"] == "compiler-artifact" and one["executable"]]


def tests_of(programs):
    """The test programs among them: each one's name, file and package folder."""
    for one in programs:
        if one["profile"]["test"]:
            folder = Path(one["manifest_path"]).parent
            yield f"{folder.name}/{one['target']['name']}", one["executable"], folder


def pack(archive):
    """Write the test programs, and the core they start, to an archive that unpacks over a checkout."""
    programs = compiled()
    listed_in = ROOT / PACKED_LIST
    tests = [[name, *(Path(path).relative_to(ROOT).as_posix() for path in paths)] for name, *paths in tests_of(programs)]
    listed_in.write_text(json.dumps({"root": str(ROOT), "tests": tests}), encoding="utf-8")
    # The programs are large and are read back once, so the quickest compression serves.
    with tarfile.open(archive, "w:gz", compresslevel=1) as packed:
        for file in (listed_in, *(Path(one["executable"]) for one in programs)):
            packed.add(file, file.relative_to(ROOT).as_posix())
    print(f"packed {len(tests)} test programs, {archive.stat().st_size // 2**20} MB")


def unpacked(archive):
    """The test programs of an archive, put where they were compiled."""
    subprocess.run(["tar", "-xzf", archive, "-C", ROOT], check=True)
    held = json.loads((ROOT / PACKED_LIST).read_text(encoding="utf-8"))
    if held["root"] != str(ROOT):
        sys.exit(f"core-tests: {archive} was compiled in {held['root']}, and this checkout is {ROOT}")
    return [(name, str(ROOT / file), ROOT / folder) for name, file, folder in held["tests"]]


def listed(program):
    """The tests of one program: each one's whole name, file, package folder and own name."""
    name, file, folder = program
    command = [file, "--list", "--format", "terse"]
    said = subprocess.run(command, cwd=folder, stdout=subprocess.PIPE, text=True, encoding="utf-8", check=True)
    ending = ": test"
    return [
        (f"{name} {line.removesuffix(ending)}", file, folder, line.removesuffix(ending))
        for line in said.stdout.splitlines()
        if line.endswith(ending)
    ]


def timings():
    lines = TIMINGS.read_text(encoding="utf-8").splitlines() if TIMINGS.is_file() else []
    rows = (line.split("\t") for line in lines if line and not line.startswith("#"))
    return {name: float(seconds) for name, seconds in rows}


def dealt(tests, share, shares):
    """The tests of one share, the longest first: each test goes to the share with least to do."""
    known = timings()
    seconds = {test[0]: known.get(test[0], QUICK_SECONDS) for test in tests}
    loads = [0.0] * shares
    mine = []
    for test in sorted(tests, key=lambda t: (-seconds[t[0]], t[0])):
        least = loads.index(min(loads))
        loads[least] += seconds[test[0]]
        if least == share - 1:
            mine.append(test)
    return mine


def surroundings():
    """The environment without what names a shift or a conversation this was started from: a test
    that inherited it would read the owner's own project in place of the folder it made."""
    return {name: value for name, value in os.environ.items() if name not in SHIFT_NAMES and not name.startswith(AGENT_NAMES)}


def ran(test):
    """Run one test: its name, its seconds, and what it said when it failed."""
    whole, file, folder, name = test
    started = time.monotonic()
    try:
        done = subprocess.run(
            [file, "--exact", name],
            cwd=folder,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=LIMIT_SECONDS,
            env=surroundings(),
        )
        failed = done.stdout.decode("utf-8", "replace") if done.returncode != 0 else None
    except subprocess.TimeoutExpired as late:
        failed = f"it did not end in {LIMIT_SECONDS}s\n{(late.stdout or b'').decode('utf-8', 'replace')}"
    return whole, time.monotonic() - started, failed


def share_of(text):
    try:
        share, shares = (int(part) for part in text.split("/"))
    except ValueError:
        raise argparse.ArgumentTypeError(f"{text} is not a share, such as 2/4") from None
    if not 1 <= share <= shares:
        raise argparse.ArgumentTypeError(f"there is no share {text}")
    return share, shares


def main():
    ask = argparse.ArgumentParser(description="Run the core's Rust tests, or one machine's share of them.")
    ask.add_argument("share", nargs="?", type=share_of, default=(1, 1), metavar="SHARE/SHARES")
    ask.add_argument("--list", action="store_true")
    ask.add_argument("--record", type=Path, metavar="FILE")
    archive = ask.add_mutually_exclusive_group()
    archive.add_argument("--pack", type=Path, metavar="FILE")
    archive.add_argument("--packed", type=Path, metavar="FILE")
    given = ask.parse_args()
    # What a test says holds signs that the code page of a Windows console may not have.
    sys.stdout.reconfigure(encoding="utf-8")
    if given.pack:
        pack(given.pack)
        return 0
    jobs = int(os.environ.get("NIGHTSHIFT_CORE_TEST_JOBS") or JOBS_PER_PROCESSOR * (os.cpu_count() or 1))

    programs = sorted(unpacked(given.packed) if given.packed else tests_of(compiled()))
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        tests = [test for some in pool.map(listed, programs) for test in some]
    mine = dealt(tests, *given.share)
    if not mine:
        print(f"core-tests: this share of {len(tests)} tests holds none", file=sys.stderr)
        return 2
    if given.list:
        print("\n".join(sorted(test[0] for test in mine)))
        return 0

    print(f"{len(mine)} of {len(tests)} tests, {jobs} at once", flush=True)
    started = time.monotonic()
    took, failures = {}, []
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for done in concurrent.futures.as_completed([pool.submit(ran, test) for test in mine]):
            name, seconds, failed = done.result()
            took[name] = seconds
            if failed is not None:
                failures.append(name)
                print(f"\nFAILED {name} ({seconds:.1f}s)\n{failed}", flush=True)
    if given.record:
        lines = (f"{name}\t{seconds:.1f}\n" for name, seconds in sorted(took.items()) if seconds >= QUICK_SECONDS)
        given.record.write_text("".join(lines), encoding="utf-8", newline="\n")
    print(f"\n{len(mine) - len(failures)} passed, {len(failures)} failed in {time.monotonic() - started:.0f}s; the slowest:")
    for name in sorted(took, key=took.get, reverse=True)[:SLOWEST_SHOWN]:
        print(f"  {took[name]:6.1f}s  {name}")
    for name in sorted(failures):
        print(f"FAILED {name}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
