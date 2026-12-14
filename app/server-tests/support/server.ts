import { type ChildProcess, execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { chmod, mkdir, readFile, writeFile } from "node:fs/promises";
import { request } from "node:http";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { API_PATHS, AUTH } from "../../contracts/api.js";
import type { AppEvent } from "../../contracts/events.js";

/** The core build these tests run: `NIGHTSHIFT_CORE_BIN`, else the workspace's debug build. */
export const coreBinary = (): string => {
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
  /** Everything the server printed so far. */
  printed(): string;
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
    let started = false;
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
      if (started) return;
      const url = RUNNING_LINE.exec(out)?.[1];
      const openUrl = OPEN_LINE.exec(out)?.[1];
      if (url === undefined || openUrl === undefined) return;
      clearTimeout(timer);
      started = true;
      child.removeAllListeners("exit");
      const key = new URL(openUrl).searchParams.get(AUTH.queryParam) ?? "";
      resolve({ url, openUrl, key, port: Number(new URL(url).port), log: () => err, printed: () => out, close: () => stopped(child) });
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

/** A project's id as the server gives it: the first characters of its path's SHA-256. */
export const projectIdOf = (path: string): string => createHash("sha256").update(path).digest("base64url").slice(0, 12);

/** Bindings of a conversation that would steer `ns` at another project or run, and the marks of a shift's own worker, which a test run from inside a shift would otherwise hand on. */
const SESSION_BINDINGS = [
  "NIGHTSHIFT_WORKSPACE",
  "NIGHTSHIFT_RUN",
  "CLAUDE_PROJECT_DIR",
  "CODEX_PROJECT_DIR",
  "CURSOR_PROJECT_DIR",
  "NIGHTSHIFT_REVIVAL",
  "NIGHTSHIFT_LEASE_NONCE",
  "NIGHTSHIFT_LEASE_GENERATION",
  "NIGHTSHIFT_WORKER_MARK",
  "NIGHTSHIFT_WORKER_MODEL",
  "NIGHTSHIFT_WORKER_EFFORT",
];

/** The environment a direct `ns` gets: this process's, without a conversation's bindings. */
export const nsChildEnv = (): Record<string, string> =>
  Object.fromEntries(Object.entries(process.env).filter((entry): entry is [string, string] => entry[1] !== undefined && !SESSION_BINDINGS.includes(entry[0])));

/** Run the checkout plugin's `ns` directly; its exit code and output whatever the exit. */
export const nsExit = (args: readonly string[], options: { readonly cwd: string; readonly env: Readonly<Record<string, string>> }) =>
  new Promise<{ code: number; stdout: string; stderr: string }>((resolve) => {
    execFile(join(pluginRoot, "runtime", "ns"), [...args], { cwd: options.cwd, env: options.env, timeout: 60_000, maxBuffer: 16 * 1024 * 1024 }, (error, stdout, stderr) => {
      const code = error === null ? 0 : typeof error.code === "number" ? error.code : 1;
      resolve({ code, stdout, stderr });
    });
  });

/** A folder holding a fake `command` that records its arguments to `argsFile`, to put first on the server's path. */
export const fakeAgentPath = async (folder: string, command: string, argsFile: string): Promise<Record<string, string>> => {
  const script = fileURLToPath(new URL("./fake-agent.mjs", import.meta.url));
  await mkdir(folder, { recursive: true });
  const launcher = join(folder, command);
  await writeFile(launcher, `#!/bin/sh\nexec "${process.execPath}" "${script}" "$@"\n`);
  await chmod(launcher, 0o755);
  return { PATH: `${folder}${delimiter}${process.env.PATH ?? ""}`, NIGHTSHIFT_FAKE_AGENT_ARGS: argsFile };
};

/** The MCP endpoint and token a fake Claude was started with, once it has started. */
export const claudeMcpOf = async (argsFile: string): Promise<{ url: string; token: string }> => {
  for (let tries = 0; tries < 250; tries += 1) {
    try {
      const args = JSON.parse(await readFile(argsFile, "utf8")) as string[];
      const config = JSON.parse(args[args.indexOf("--mcp-config") + 1] ?? "{}") as { mcpServers: Record<string, { url: string; headers: { Authorization: string } }> };
      const server = Object.values(config.mcpServers)[0];
      if (server !== undefined) return { url: server.url, token: server.headers.Authorization.replace(/^Bearer /, "") };
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  }
  throw new Error(`the fake agent never wrote ${argsFile}`);
};

/** Puts `projects` on the app's project list in a config folder under `root`, and answers that config folder. */
export const registerProjects = async (root: string, projects: readonly string[]): Promise<string> => {
  const config = join(root, "config");
  await mkdir(join(config, "nightshift"), { recursive: true });
  await writeFile(join(config, "nightshift", "projects.md"), projects.map((project) => `${project}\n`).join(""));
  return config;
};
