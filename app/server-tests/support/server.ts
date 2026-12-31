import { type ChildProcess, execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { appendFile, chmod, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { request } from "node:http";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { API_PATHS, AUTH } from "../../contracts/api.js";
import { type AppEvent, EVENT_TYPES } from "../../contracts/events.js";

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

/**
 * The registry's answer an app started by a test reads: nothing published past 0.0.0, so it fetches
 * no screens and offers no update. A test that needs published versions passes its own.
 */
const unpublished = `${new URL("./registry/", import.meta.url).href}{package}`;
/**
 * Where an app started by a test looks for a release of the screens: a folder that holds none, so
 * the screens its plugin names are not downloaded as it starts.
 */
const noReleases = `${new URL("./registry/releases/", import.meta.url).href}app-v{version}`;

const WINDOWS = process.platform === "win32";
const windowsFolder = process.env.SystemRoot ?? "C:\\Windows";

/** The folders of the system's own tools (OpenSSH among them on Windows) and Git, for a server that must find no agent of the computer the tests run on. */
export const systemPath = (WINDOWS ? [join(windowsFolder, "System32"), join(windowsFolder, "System32", "OpenSSH"), join(process.env.ProgramFiles ?? "C:\\Program Files", "Git", "cmd")] : ["/usr/bin", "/bin"]).join(delimiter);

/** A new temporary folder, by the one name the core gives it: Windows hands out a shortened one. */
export const temporaryFolder = async (prefix: string): Promise<string> => {
  const folder = await mkdtemp(join(tmpdir(), prefix));
  return WINDOWS ? realpath(folder) : folder;
};

/**
 * Removes a test's folder. Windows keeps a file busy for a moment after the process that had it
 * open is gone, so a busy or not yet empty folder is tried again.
 */
export const removeFolder = (folder: string): Promise<void> => rm(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });

/**
 * Whether `name` is a lock a running command holds for a moment: `.lock.d`, `.settings.lock.d` and
 * their like, or the folder beside one, such as `.lock.d.8976-2`, that it is made in and removed from.
 */
const isLock = (name: string): boolean => /\.lock\.d(?:\.\d+-\d+)?$/.test(name);

/** Whether `name` is there for a moment only: a lock, or a file on its way to its place, such as `..list-seen.8976-1.part`. */
export const isPassing = (name: string): boolean => isLock(name) || /^\..+\.\d+-\d+\.part$/.test(name);

/** Every person, as Windows names them in a file's rights. */
const EVERYBODY = "*S-1-1-0";

/**
 * Lets nobody add a file to `folder` until the call it resolves with is made. Windows keeps that
 * right in the folder's access list, the others in its mode.
 */
export const shut = async (folder: string): Promise<() => Promise<void>> => {
  if (process.platform !== "win32") {
    await chmod(folder, 0o500);
    return () => chmod(folder, 0o700);
  }
  const rights = async (...change: string[]): Promise<void> => {
    await promisify(execFile)(join(windowsFolder, "System32", "icacls.exe"), [folder, ...change]);
  };
  await rights("/deny", `${EVERYBODY}:(WD)`);
  return () => rights("/remove:d", EVERYBODY);
};

/**
 * The system's own variables, which Windows gives every process and PowerShell's process queries
 * and OpenSSH read; none names a person's folder or an agent.
 */
const WINDOWS_ESSENTIALS = [
  "SystemRoot", "SystemDrive", "windir", "ComSpec", "PATHEXT", "TEMP", "TMP", "OS",
  "COMPUTERNAME", "USERNAME", "USERDOMAIN", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE", "PROCESSOR_IDENTIFIER", "PROCESSOR_LEVEL", "PROCESSOR_REVISION",
  "ProgramData", "ALLUSERSPROFILE", "PUBLIC", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "CommonProgramFiles", "CommonProgramFiles(x86)", "CommonProgramW6432", "PSModulePath",
];

/**
 * `env` as this system reads it. Tests name a person's folders the XDG way; on Windows the same
 * folders are handed over as `USERPROFILE`, `APPDATA` and `LOCALAPPDATA`.
 */
export const personEnv = (env: Readonly<Record<string, string>>): Record<string, string> => {
  if (!WINDOWS) return { ...env };
  const essentials = WINDOWS_ESSENTIALS.flatMap((name) => (process.env[name] === undefined ? [] : [[name, process.env[name]] as const]));
  const home = env.HOME;
  const config = env.XDG_CONFIG_HOME ?? (home === undefined ? undefined : join(home, ".config"));
  const data = env.XDG_DATA_HOME ?? (home === undefined ? undefined : join(home, ".local", "share"));
  return { ...Object.fromEntries(essentials), ...env, ...(home === undefined ? {} : { USERPROFILE: home }), ...(config === undefined ? {} : { APPDATA: config }), ...(data === undefined ? {} : { LOCALAPPDATA: data }) };
};

const RUNNING_LINE = /^Nightshift is running at (http:\/\/\S+)$/m;
const OPEN_LINE = /^(http:\/\/\S+\?\S+)$/m;
const KEY_LINE = new RegExp(`the header ${AUTH.headerName}: (\\S+)$`, "m");
const START_TIMEOUT_MS = 10_000;

export interface RunningServer {
  readonly url: string;
  /** The link that signs one browser in, once. */
  readonly openUrl: string;
  readonly port: number;
  /** The server's process id. */
  readonly pid: number | undefined;
  readonly key: string;
  /** Everything the server wrote to its error stream so far. */
  log(): string;
  /** Everything the server printed so far. */
  printed(): string;
  close(): Promise<void>;
}

/** Stops the server and, on Windows, every process it started: they outlive it there, holding its files. */
const stopped = (child: ChildProcess): Promise<void> =>
  new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) {
      resolve();
      return;
    }
    child.once("exit", () => { resolve(); });
    if (WINDOWS && child.pid !== undefined) {
      execFile("taskkill", ["/pid", String(child.pid), "/T", "/F"], (error) => {
        if (error !== null && child.exitCode === null) child.kill();
      });
      return;
    }
    child.kill();
  });

/**
 * The processes started under each of `pids`, one line each: id, parent, name and command line.
 * Windows only, where it reads them from CIM; elsewhere nothing.
 */
export const processesUnder = (pids: readonly number[]): Promise<string> =>
  new Promise((resolve) => {
    if (!WINDOWS || pids.length === 0) {
      resolve("");
      return;
    }
    const script = `$all = Get-CimInstance Win32_Process; $seen = @(${pids.join(",")}); do { $more = @($all | Where-Object { $seen -contains $_.ParentProcessId -and $seen -notcontains $_.ProcessId }); $seen += $more.ProcessId } while ($more.Count -gt 0); $all | Where-Object { $seen -contains $_.ProcessId } | ForEach-Object { "$($_.ProcessId) <- $($_.ParentProcessId) $($_.Name): $($_.CommandLine)" }`;
    execFile(join(windowsFolder, "System32", "WindowsPowerShell", "v1.0", "powershell.exe"), ["-NoProfile", "-NonInteractive", "-Command", script], { timeout: 30_000 }, (error, stdout, stderr) => {
      resolve(error === null ? stdout : `the processes could not be listed: ${error.message}\n${stderr}`);
    });
  });

/** Every server the current test started, closed or not, so a failed test can show what each said. */
export const startedServers = new Set<RunningServer>();

/** Start an `ns ui` of its own, on a free port, with `env` as its whole environment, and read its link. */
export const startServer = (env: Readonly<Record<string, string>>, args: readonly string[] = []): Promise<RunningServer> =>
  new Promise((resolve, reject) => {
    const child = spawn(coreBinary(), ["ui", "--isolated", "--port", "0", "--no-open", ...args], {
      env: { PATH: process.env.PATH ?? "", NIGHTSHIFT_UPDATES_INDEX: unpublished, NIGHTSHIFT_UI_MIRROR: noReleases, ...personEnv(env) },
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
      const key = KEY_LINE.exec(out)?.[1];
      if (url === undefined || openUrl === undefined || key === undefined) return;
      clearTimeout(timer);
      started = true;
      child.removeAllListeners("exit");
      const server: RunningServer = {
        url,
        openUrl,
        key,
        port: Number(new URL(url).port),
        pid: child.pid,
        log: () => err,
        printed: () => out,
        close: () => stopped(child),
      };
      startedServers.add(server);
      resolve(server);
    });
  });

/** A call to the API with the app's key. */
export const call = (server: RunningServer, path: string, body?: unknown): Promise<Response> =>
  fetch(`${server.url}${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { [AUTH.headerName]: server.key, "content-type": "application/json" },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });

/** How long a watch on macOS can take to start; a change in that moment is not reported. */
export const WATCH_START_MS = 300;

/**
 * Makes the change `write` until `event` is heard. A busy computer starts the watch late, and what
 * was written before that is part of what the app finds rather than a change it tells.
 */
export const heardOnceWritten = async <T>(event: Promise<T>, write: () => Promise<unknown>): Promise<T> => {
  const heard = { yet: false };
  void event.then(() => { heard.yet = true; });
  while (!heard.yet) {
    await write();
    await Promise.race([event, new Promise((resolve) => setTimeout(resolve, WATCH_START_MS))]);
  }
  return event;
};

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

/**
 * Resolves once the app follows the shifts of a project it has just started with. It tells of a
 * change only after it has read every shift as it stood, so what a test writes from here on is new
 * to it. `log` is the shift log at `file` as the app names it.
 */
export const followed = async (server: RunningServer, file: string, log: string): Promise<void> => {
  const heard = await nextEvent(server, (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes(log));
  await heardOnceWritten(heard.event, () => appendFile(file, "\n"));
  heard.close();
};

/** A project's id as the server gives it: the first characters of its path's SHA-256. */
export const projectIdOf = (path: string): string => createHash("sha256").update(path).digest("base64url").slice(0, 12);

/** Bindings of a conversation that would steer `ns` at another project or run, and the marks of a shift's own worker, which a test run from inside a shift would otherwise hand on. */
const SESSION_BINDINGS = [
  "NIGHTSHIFT_WORKSPACE",
  "NIGHTSHIFT_SHIFT",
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

/** The program and arguments that run the checkout plugin's `ns` with `args`, through the launcher this system uses. */
export const nsCommand = (args: readonly string[]): [string, string[]] =>
  WINDOWS
    ? [join(windowsFolder, "System32", "WindowsPowerShell", "v1.0", "powershell.exe"), ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(pluginRoot, "runtime", "windows", "ns.ps1"), ...args]]
    : [join(pluginRoot, "runtime", "ns"), [...args]];

/** Run the checkout plugin's `ns` directly; its exit code and output whatever the exit. */
export const nsExit = (args: readonly string[], options: { readonly cwd: string; readonly env: Readonly<Record<string, string>> }) =>
  new Promise<{ code: number; stdout: string; stderr: string }>((resolve) => {
    execFile(...nsCommand(args), { cwd: options.cwd, env: personEnv(options.env), timeout: 60_000, maxBuffer: 16 * 1024 * 1024 }, (error, stdout, stderr) => {
      const code = error === null ? 0 : typeof error.code === "number" ? error.code : 1;
      resolve({ code, stdout, stderr });
    });
  });

/** Puts a `command` that runs the Node script `script` in `folder`. */
export const fakeCommand = async (folder: string, command: string, script: string): Promise<void> => {
  await mkdir(folder, { recursive: true });
  const launcher = join(folder, WINDOWS ? `${command}.cmd` : command);
  await writeFile(launcher, WINDOWS ? `@"${process.execPath}" "${script}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${script}" "$@"\n`);
  await chmod(launcher, 0o755);
};

/** A folder holding a fake `command` that records its arguments to `argsFile`, to put first on the server's path. */
export const fakeAgentPath = async (folder: string, command: string, argsFile: string): Promise<Record<string, string>> => {
  await fakeCommand(folder, command, fileURLToPath(new URL("./fake-agent.mjs", import.meta.url)));
  return { PATH: `${folder}${delimiter}${process.env.PATH ?? ""}`, NIGHTSHIFT_FAKE_AGENT_ARGS: argsFile };
};

/** The MCP endpoint and token a fake Claude was started with, once it has started. */
export const claudeMcpOf = async (argsFile: string): Promise<{ url: string; token: string }> => {
  for (let tries = 0; tries < 250; tries += 1) {
    try {
      const args = JSON.parse(await readFile(argsFile, "utf8")) as string[];
      // The token stands in a file only its user can read, never in the arguments.
      const config = JSON.parse(await readFile(args[args.indexOf("--mcp-config") + 1] ?? "", "utf8")) as { mcpServers: Record<string, { url: string; headers: { Authorization: string } }> };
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
