import { afterEach, beforeEach } from "vitest";
import { startedServers } from "./server.js";

beforeEach(() => {
  startedServers.clear();
});

// A failed test shows what each server it started wrote to its error stream: the cause of a
// refusal or a timeout is often only there. This runs after the test's own clean-up has closed them.
afterEach(({ task }) => {
  if (task.result?.state !== "fail") return;
  for (const server of startedServers) {
    const log = server.log().trim();
    if (log !== "") console.error(`ns ui at ${server.url} wrote:\n${log}`);
  }
});
