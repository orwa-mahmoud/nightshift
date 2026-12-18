import { mkdir, realpath, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH } from "../contracts/api.js";
import { CATALOG_MCP_PATH } from "../contracts/catalog.js";
import { PLUGIN_INSTALL_URL } from "../contracts/plugin.js";
import { contractDigest } from "../tools/contract-digest.js";
import { call, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

describe("ns ui", () => {
  let home: string;
  let env: Record<string, string>;
  let app: RunningServer | undefined;

  beforeEach(async () => {
    home = await temporaryFolder("nightshift-cli-");
    env = { HOME: home, XDG_CONFIG_HOME: join(home, "config") };
  });

  afterEach(async () => {
    await app?.close();
    await removeFolder(home);
  });

  it("prints the link that signs a browser in, where agents reach the catalog, and how to get the plugin", async () => {
    const running = await startServer(env);
    app = running;
    await expect.poll(() => running.printed()).toContain(PLUGIN_INSTALL_URL);
    const printed = running.printed();
    expect(printed).toMatch(/Nightshift is running at http:\/\/127\.0\.0\.1:\d+/);
    expect(printed).toContain(`?${AUTH.queryParam}=`);
    expect(printed).toContain(`${CATALOG_MCP_PATH} with the header ${AUTH.headerName}`);
  });

  it("uses the copy Codex installed when Codex is the only host with Nightshift", async () => {
    const codexHome = join(home, "Codex files");
    const cache = join(codexHome, "plugins", "cache", "nightshift", "nightshift");
    const root = join(cache, "0.54.1");
    await mkdir(join(root, "runtime"), { recursive: true });
    await writeFile(join(root, "runtime", "ns"), "#!/usr/bin/env bash\n", { mode: 0o755 });
    // A copy Codex can run holds its launcher and the core the launcher finds.
    await writeFile(join(root, "runtime", "core-locations"), "bin/ns\n");
    await mkdir(join(root, "bin"));
    // The core is the one the system runs: ns.exe on Windows.
    await writeFile(join(root, "bin", process.platform === "win32" ? "ns.exe" : "ns"), "#!/usr/bin/env bash\n", { mode: 0o755 });
    await mkdir(join(root, ".codex-plugin"));
    await writeFile(join(root, ".codex-plugin", "plugin.json"), JSON.stringify({ name: "nightshift", version: "0.54.1" }));
    // A folder without the runtime is not a copy Codex can run.
    await mkdir(join(cache, "0.55.0"));
    await writeFile(join(codexHome, "config.toml"), '[plugins."nightshift@nightshift"]\nenabled = true\n');
    const running = await startServer({ ...env, CODEX_HOME: codexHome });
    app = running;
    await expect.poll(() => running.printed()).toContain(CATALOG_MCP_PATH);
    expect(running.printed()).not.toContain(PLUGIN_INSTALL_URL);
    const status = await (await call(running, API_PATHS.plugin)).json();
    expect(status).toEqual({ installed: true, source: "codex", root: await realpath(root), version: "0.54.1" });
  });
});

describe("the screens' manifest", () => {
  let home: string;
  let app: RunningServer | undefined;

  beforeEach(async () => {
    home = await temporaryFolder("nightshift-manifest-");
  });

  afterEach(async () => {
    await app?.close();
    await removeFolder(home);
  });

  const serve = async (contract: string): Promise<string> => {
    const ui = join(home, "ui");
    await mkdir(ui, { recursive: true });
    await writeFile(join(ui, "index.html"), "<!doctype html><title>Nightshift</title>");
    await writeFile(join(ui, "manifest.json"), JSON.stringify({ version: "0.1.0", contract }));
    const running = await startServer({ HOME: home, XDG_CONFIG_HOME: join(home, "config"), NIGHTSHIFT_APP_UI_ROOT: ui });
    app = running;
    await expect.poll(() => running.printed()).toContain(PLUGIN_INSTALL_URL);
    return running.printed();
  };

  it("names no mismatch when the screens were built against the core's own contract", async () => {
    expect(await serve(contractDigest(fileURLToPath(new URL("../contracts", import.meta.url))))).not.toContain("were built for another core");
  });

  it("says so when the screens were built against another contract", async () => {
    expect(await serve("0".repeat(64))).toContain("were built for another core");
  });
});
