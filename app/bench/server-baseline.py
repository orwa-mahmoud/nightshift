"""Measure the app's local server: request latency, the delay from a record written on disk to its
event on the stream, and the server's memory, with a given number of workspaces each holding a run
that is being written to.

    python3 app/bench/server-baseline.py --runs 6 -- <server command and arguments>

The command must print the app's link, with its key, on a line of its standard output. The script
works in a folder of its own under the person's cache folder, gives the server a home of its own
there, adds one copy of the harbor sample workspace per run, and removes everything afterwards.
It prints one JSON object.
"""

import argparse
import http.client
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import threading
import time
import urllib.parse

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SAMPLE = os.path.join(REPO, "app", "fixtures", "harbor")
RUN = "tidy-logs"
REQUESTS = 60
WRITES = 20
WRITE_EVERY = 0.5


def percentile(values, p):
    ordered = sorted(values)
    return round(ordered[min(len(ordered) - 1, int(len(ordered) * p))] * 1000, 2)


def rss_kib(pid):
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout
    return int(out.strip() or 0)


def app_link(line):
    """The origin, port and key of the app's link on `line`, or None when the line carries none."""
    for word in line.split():
        parts = urllib.parse.urlsplit(word)
        key = urllib.parse.parse_qs(parts.query).get("key", [""])[0]
        if parts.hostname == "127.0.0.1" and parts.port and re.fullmatch(r"[A-Za-z0-9_-]+", key):
            return f"{parts.scheme}://{parts.netloc}", parts.port, key
    return None


class Server:
    def __init__(self, command, home):
        env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=os.path.join(home, ".config"))
        self.proc = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     env=env, text=True)
        deadline = time.time() + 60
        while time.time() < deadline:
            line = self.proc.stdout.readline()
            if not line:
                sys.exit("the server ended before printing its link")
            link = app_link(line)
            if link:
                self.origin, self.port, self.key = link
                threading.Thread(target=self._drain, daemon=True).start()
                return
        sys.exit("the server printed no link within a minute")

    def _drain(self):
        with open(os.devnull, "w", encoding="utf-8") as sink:
            shutil.copyfileobj(self.proc.stdout, sink)

    def headers(self, extra=None):
        h = {"Host": f"127.0.0.1:{self.port}", "x-nightshift-key": self.key, "Origin": self.origin}
        h.update(extra or {})
        return h

    def request(self, method, path, body=None):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=30)
        data = None if body is None else json.dumps(body)
        extra = {} if body is None else {"Content-Type": "application/json"}
        conn.request(method, path, body=data, headers=self.headers(extra))
        resp = conn.getresponse()
        payload = resp.read()
        conn.close()
        if resp.status >= 400:
            sys.exit(f"{method} {path} answered {resp.status}: {payload[:300]!r}")
        return json.loads(payload) if payload else None

    def stop(self):
        self.proc.terminate()
        try:
            self.proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def records_changed_project(line):
    """The project id of a records-changed event on one line of the event stream, or None."""
    if not line.startswith(b"data:"):
        return None
    try:
        event = json.loads(line[5:].strip())
    except ValueError:
        return None
    if event.get("type") != "records-changed":
        return None
    return event.get("projectId")


def listen_for_changes(server, written, delays, lock, done):
    """Read the event stream until `done`, timing each records-changed event against its write."""
    conn = http.client.HTTPConnection("127.0.0.1", server.port, timeout=60)
    conn.request("GET", "/api/events", headers=server.headers({"Accept": "text/event-stream"}))
    resp = conn.getresponse()
    while not done.is_set():
        line = resp.fp.readline()
        if not line:
            return
        project = records_changed_project(line)
        if project is None:
            continue
        with lock:
            at = written.pop(project, None)
        if at is not None:
            delays.append(time.time() - at)


def stream_delays(server, projects, files):
    """Write to each run's shift log in turn and time each write's records-changed event."""
    written = {}
    delays = []
    lock = threading.Lock()
    done = threading.Event()
    threading.Thread(target=listen_for_changes, args=(server, written, delays, lock, done),
                     daemon=True).start()
    time.sleep(1.5)
    for n in range(WRITES):
        for project, path in zip(projects, files):
            with lock:
                written[project] = time.time()
            with open(path, "a", encoding="utf-8") as f:
                f.write(f"- bench {n}\n")
        time.sleep(WRITE_EVERY)
    time.sleep(2)
    done.set()
    return delays, WRITES * len(projects)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", type=int, required=True)
    ap.add_argument("command", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    command = a.command[1:] if a.command[:1] == ["--"] else a.command
    base = os.path.join(os.path.expanduser("~"), ".cache", f"nightshift-bench-{os.getpid()}")
    os.makedirs(base)
    try:
        home = os.path.join(base, "home")
        os.makedirs(home)
        workspaces = []
        for i in range(a.runs):
            ws = os.path.join(base, f"ws-{i}")
            shutil.copytree(SAMPLE, ws, ignore=shutil.ignore_patterns("node_modules", ".git"))
            workspaces.append(ws)
        server = Server(command, home)
        try:
            time.sleep(1)
            idle = rss_kib(server.proc.pid)
            projects = [server.request("POST", "/api/projects/add", {"path": ws})["project"]["id"]
                        for ws in workspaces]
            first = urllib.parse.quote(projects[0])
            routes = ["/api/projects", f"/api/projects/{first}/shifts",
                      f"/api/projects/{first}/shifts/{RUN}", f"/api/projects/{first}/history"]
            latency = {}
            for route in routes:
                times = []
                for _ in range(REQUESTS):
                    start = time.time()
                    server.request("GET", route)
                    times.append(time.time() - start)
                latency[re.sub(r"/api/projects/[^/]+", "/api/projects/:p", route)] = {
                    "p50_ms": percentile(times, 0.5), "p95_ms": percentile(times, 0.95)}
            logs = [os.path.join(ws, ".nightshift", "runs", RUN, "run", "shift-log.md")
                    for ws in workspaces]
            peak = [rss_kib(server.proc.pid)]
            sampler = threading.Event()

            def sample():
                while not sampler.is_set():
                    peak.append(rss_kib(server.proc.pid))
                    time.sleep(0.2)

            threading.Thread(target=sample, daemon=True).start()
            delays, sent = stream_delays(server, projects, logs)
            sampler.set()
            out = {
                "runs": a.runs,
                "command": os.path.basename(command[0]) if command else "",
                "latency": latency,
                "stream": {"writes": sent, "events": len(delays),
                           "p50_ms": percentile(delays, 0.5) if delays else None,
                           "p95_ms": percentile(delays, 0.95) if delays else None,
                           "mean_ms": round(statistics.mean(delays) * 1000, 2) if delays else None},
                "memory_kib": {"idle": idle, "peak": max(peak)},
            }
            print(json.dumps(out))
        finally:
            server.stop()
    finally:
        shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    main()
