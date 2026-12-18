import { afterEach, beforeEach } from "vitest";
import { processesUnder, startedServers } from "./server.js";

/** How long a request waits before the processes each server started are listed. */
const SLOW_MS = 15_000;

/** Every request the current test sent that has not answered yet, with when it was sent. */
const unanswered = new Map<number, { readonly request: string; readonly sent: number }>();
/** The servers' processes, listed while a request waited past `SLOW_MS`. */
const listed: string[] = [];
let sentCount = 0;
const send = globalThis.fetch;
globalThis.fetch = async (input: string | URL | Request, init?: RequestInit): Promise<Response> => {
  const id = (sentCount += 1);
  const url = input instanceof Request ? input.url : String(input);
  const request = `${init?.method ?? (input instanceof Request ? input.method : "GET")} ${url}`;
  unanswered.set(id, { request, sent: Date.now() });
  const slow = setTimeout(() => {
    const pids = [...startedServers].flatMap((server) => (server.pid === undefined ? [] : [server.pid]));
    void processesUnder(pids).then((processes) => {
      if (processes.trim() !== "") listed.push(`processes while ${request} waited ${String(SLOW_MS)} ms:\n${processes.trimEnd()}`);
    });
  }, SLOW_MS);
  try {
    return await send(input, init);
  } finally {
    clearTimeout(slow);
    unanswered.delete(id);
  }
};

beforeEach(() => {
  startedServers.clear();
  unanswered.clear();
  listed.length = 0;
});

// A failed test shows what each server it started wrote to its error stream, each request it was
// still waiting on, and on Windows the processes the servers had started while a request waited:
// the cause of a refusal or a timeout is often only there. This runs after the test's own clean-up
// has closed them.
afterEach(({ task }) => {
  if (task.result?.state !== "fail") return;
  const now = Date.now();
  for (const { request, sent } of unanswered.values()) console.error(`no answer after ${String(now - sent)} ms: ${request}`);
  for (const processes of listed) console.error(processes);
  for (const server of startedServers) {
    const log = server.log().trim();
    if (log !== "") console.error(`ns ui at ${server.url} wrote:\n${log}`);
  }
});
