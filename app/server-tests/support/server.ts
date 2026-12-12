import { type ChildProcess, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { request } from "node:http";
import { fileURLToPath } from "node:url";
import { API_PATHS, AUTH } from "../../contracts/api.js";
import type { AppEvent } from "../../contracts/events.js";

/** The core build these tests run: `NIGHTSHIFT_CORE_BIN`, else the workspace's debug build. */
const coreBinary = (): string => {
  const named = process.env.NIGHTSHIFT_CORE_BIN;
  if (named !== undefined && named !== "") return named;
  const built = fileURLToPath(new URL(`../../../core/target/debug/ns${process.platform === "win32" ? ".exe" : ""}`, import.meta.url));
  if (!existsSync(built)) throw new Error(`no core build at ${built}; run cargo build --manifest-path core/Cargo.toml first`);
  return built;
};

/** The plugin copy in this checkout, which the server reports and runs. */
export const pluginRoot = fileURLToPath(new URL("../../../plugins/nightshift", import.meta.url));

const RUNNING_LINE = /^Nightshift is running at (http:\/\/\S+)$/m;
const OPEN_LINE = /^(http:\/\/\S+\?\S+)$/m;
const START_TIMEOUT_MS = 10_000;

export interface RunningServer {
  readonly url: string;
  readonly openUrl: string;
  readonly port: number;
  readonly key: string;
  /** Everything the server wrote to its error stream so far. */
  log(): string;
  close(): Promise<void>;
}

const stopped = (child: ChildProcess): Promise<void> =>
  new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) {
      resolve();
      return;
    }
    child.once("exit", () => { resolve(); });
    child.kill();
  });

/** Start `ns ui` on a free port with `env` as its whole environment, and read its link. */
export const startServer = (env: Readonly<Record<string, string>>, args: readonly string[] = []): Promise<RunningServer> =>
  new Promise((resolve, reject) => {
    const child = spawn(coreBinary(), ["ui", "--port", "0", "--no-open", ...args], {
      env: { PATH: process.env.PATH ?? "", ...env },
      stdio: ["ignore", "pipe", "pipe"],
    });
    let out = "";
    let err = "";
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`ns ui printed no link within ${String(START_TIMEOUT_MS)} ms:\n${out}\n${err}`));
    }, START_TIMEOUT_MS);
    child.stderr.setEncoding("utf8").on("data", (chunk: string) => { err += chunk; });
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`ns ui exited with ${String(code)} before it printed its link:\n${out}\n${err}`));
    });
    child.stdout.setEncoding("utf8").on("data", (chunk: string) => {
      out += chunk;
      const url = RUNNING_LINE.exec(out)?.[1];
      const openUrl = OPEN_LINE.exec(out)?.[1];
      if (url === undefined || openUrl === undefined) return;
      clearTimeout(timer);
      child.removeAllListeners("exit");
      const key = new URL(openUrl).searchParams.get(AUTH.queryParam) ?? "";
      resolve({ url, openUrl, key, port: Number(new URL(url).port), log: () => err, close: () => stopped(child) });
    });
  });

/** A call to the API with the app's key. */
export const call = (server: RunningServer, path: string, body?: unknown): Promise<Response> =>
  fetch(`${server.url}${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { [AUTH.headerName]: server.key, "content-type": "application/json" },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });

/** Open the live stream and resolve with the first event that matches. */
export const nextEvent = (server: RunningServer, matches: (event: AppEvent) => boolean) =>
  new Promise<{ event: Promise<AppEvent>; close: () => void }>((ready, fail) => {
    const req = request(`${server.url}${API_PATHS.events}`, { headers: { [AUTH.headerName]: server.key } }, (res) => {
      let buffer = "";
      let resolveEvent: (event: AppEvent) => void = () => undefined;
      const event = new Promise<AppEvent>((resolve) => {
        resolveEvent = resolve;
      });
      res.setEncoding("utf8");
      res.on("data", (chunk: string) => {
        buffer += chunk;
        for (const block of buffer.split("\n\n")) {
          const data = block.split("\n").find((line) => line.startsWith("data: "));
          if (data === undefined) continue;
          const parsed = JSON.parse(data.slice("data: ".length)) as AppEvent;
          if (matches(parsed)) resolveEvent(parsed);
        }
        buffer = buffer.slice(buffer.lastIndexOf("\n\n") + 2);
      });
      ready({ event, close: () => req.destroy() });
    });
    req.on("error", fail);
    req.end();
  });
