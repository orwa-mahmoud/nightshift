import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../../contracts/api.js";
import { PLUGIN_INSTALL_URL } from "../../contracts/plugin.js";
import { type CliIo, runCli, USAGE_EXIT_CODE } from "./cli.js";

/** The command's own terminal: what it printed, how it was asked to stop, and how it exited. */
const terminal = (args: readonly string[], env: Readonly<Record<string, string>>) => {
  const out: string[] = [];
  const err: string[] = [];
  let stop: (() => void) | undefined;
  let exited: (code: number) => void = () => undefined;
  const exit = new Promise<number>((resolve) => {
    exited = resolve;
  });
  const io: CliIo = {
    args,
    env,
    platform: "linux",
    out: (text) => out.push(text),
    err: (text) => err.push(text),
    onStopRequest: (handler) => {
      stop = handler;
    },
    exit: (code) => { exited(code); },
  };
  return { io, out, err, exit, stop: () => stop?.() };
};

describe("the nightshift-agents command", () => {
  let home: string;
  let env: Record<string, string>;

  beforeEach(async () => {
    home = await mkdtemp(join(tmpdir(), "nightshift-cli-"));
    env = { HOME: home, XDG_CONFIG_HOME: join(home, "config"), PATH: process.env.PATH ?? "" };
  });

  afterEach(async () => {
    await rm(home, { recursive: true, force: true });
  });

  it("prints its help, and refuses a port it cannot use", async () => {
    const help = terminal(["--help"], env);
    expect(await runCli(help.io)).toBe(0);
    expect(help.out.join("")).toContain("Usage: nightshift-agents [--port <number>] [--no-open]");

    const badPort = terminal(["--port", "70000"], env);
    expect(await runCli(badPort.io)).toBe(USAGE_EXIT_CODE);
    expect(badPort.err.join("")).toBe('--port must be a number from 0 to 65535, got "70000"\n');
    await expect(runCli(terminal(["--colour"], env).io)).rejects.toThrow("Unknown option '--colour'");
  });

  it("starts the app, prints the link that signs a browser in, and closes when asked", async () => {
    const started = terminal(["--port", "0", "--no-open"], env);
    expect(await runCli(started.io)).toBe(0);
    const printed = started.out.join("");
    expect(printed).toMatch(/Nightshift is running at http:\/\/127\.0\.0\.1:\d+/);
    expect(printed).toContain(`?${AUTH.queryParam}=`);
    expect(printed).toContain(`with the header ${AUTH.headerName}`);
    expect(printed).toContain(PLUGIN_INSTALL_URL);
    started.stop();
    expect(await started.exit).toBe(0);
  });
});
