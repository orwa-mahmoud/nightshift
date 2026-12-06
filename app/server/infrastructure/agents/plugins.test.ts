import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { antigravityPluginFromList, codexPluginFromList, pluginProbe } from "./plugins.js";

const CODEX_LIST = `Marketplace \`nightshift\`
/Users/ana/.codex/.tmp/marketplaces/nightshift/.agents/plugins/marketplace.json

PLUGIN                 STATUS              VERSION  SOURCE
nightshift@nightshift  installed, enabled  0.53.0   /Users/ana/.codex/plugins/cache/nightshift/nightshift
`;

describe("each agent's plugin", () => {
  it("reads Codex's table and Antigravity's JSON", () => {
    expect(codexPluginFromList(CODEX_LIST)).toEqual({ installed: true, version: "0.53.0" });
    expect(codexPluginFromList("PLUGIN STATUS VERSION SOURCE\n")).toEqual({ installed: false, version: null });
    expect(antigravityPluginFromList(JSON.stringify([{ name: "nightshift", version: "0.52.0" }]))).toEqual({ installed: true, version: "0.52.0" });
    expect(antigravityPluginFromList("[]")).toEqual({ installed: false, version: null });
  });

  it("installs through the agent's own commands, marketplace first, and updates with its update command", async () => {
    const run = vi.fn(() => Promise.resolve(""));
    const probe = pluginProbe("/home/ana", run);
    await probe.install("claude", false);
    expect(run.mock.calls).toEqual([
      ["claude", ["plugin", "marketplace", "add", "orwa-mahmoud/nightshift"]],
      ["claude", ["plugin", "install", "nightshift@nightshift"]],
    ]);
    run.mockClear();
    await probe.install("claude", true);
    expect(run.mock.calls).toEqual([["claude", ["plugin", "update", "nightshift@nightshift"]]]);
    await expect(probe.install("cursor", false)).rejects.toThrow(/no command/);
  });

  it("reads an agent whose CLI is missing as having no plugin", async () => {
    const missing = Object.assign(new Error("spawn agy ENOENT"), { code: "ENOENT" });
    const probe = pluginProbe("/home/ana", () => Promise.reject(new Error("agy plugin list --json failed", { cause: missing })));
    expect(await probe.pluginOf("antigravity")).toEqual({ installed: false, version: null });
  });

  it("reads Claude Code's own list of installed plugins, and none when it has no list", async () => {
    const home = await mkdtemp(join(tmpdir(), "nightshift-plugins-"));
    try {
      const run = vi.fn(() => Promise.resolve(""));
      expect(await pluginProbe(home, run).pluginOf("claude")).toEqual({ installed: false, version: null });
      await mkdir(join(home, ".claude", "plugins"), { recursive: true });
      const list = join(home, ".claude", "plugins", "installed_plugins.json");
      await writeFile(list, JSON.stringify({ plugins: { "nightshift@nightshift": [{ version: "0.53.0" }] } }));
      expect(await pluginProbe(home, run).pluginOf("claude")).toEqual({ installed: true, version: "0.53.0" });
      await writeFile(list, JSON.stringify({ plugins: { "nightshift@nightshift": [{}] } }));
      expect(await pluginProbe(home, run).pluginOf("claude")).toEqual({ installed: true, version: null });
      await writeFile(list, JSON.stringify({ plugins: {} }));
      expect(await pluginProbe(home, run).pluginOf("claude")).toEqual({ installed: false, version: null });
      await writeFile(list, "{ not json");
      await expect(pluginProbe(home, run).pluginOf("claude")).rejects.toThrow("reading Claude Code's plugin list failed");
      expect(run).not.toHaveBeenCalled();
    } finally {
      await rm(home, { recursive: true, force: true });
    }
  });

  it("asks Codex and Antigravity through their own list commands, and knows Cursor offers none", async () => {
    const run = vi.fn((command: string) =>
      Promise.resolve(command === "codex" ? CODEX_LIST : JSON.stringify({ plugins: [{ name: "other" }, { name: "nightshift" }] })),
    );
    const probe = pluginProbe("/home/ana", run);
    expect(await probe.pluginOf("codex")).toEqual({ installed: true, version: "0.53.0" });
    expect(await probe.pluginOf("antigravity")).toEqual({ installed: true, version: null });
    expect(await probe.pluginOf("cursor")).toEqual({ installed: false, version: null });
    expect(run.mock.calls).toEqual([
      ["codex", ["plugin", "list"]],
      ["agy", ["plugin", "list", "--json"]],
    ]);
    expect(probe.canInstall("codex")).toBe(true);
    expect(probe.canInstall("antigravity")).toBe(false);
    expect(codexPluginFromList("nightshift@nightshift  available  0.53.0  source\n")).toEqual({ installed: false, version: null });
    expect(antigravityPluginFromList(JSON.stringify({ plugins: "none" }))).toEqual({ installed: false, version: null });
  });

  it("passes on a failure other than a missing CLI", async () => {
    const probe = pluginProbe("/home/ana", () => Promise.reject(new Error("codex plugin list failed: not signed in")));
    await expect(probe.pluginOf("codex")).rejects.toThrow("not signed in");
  });
});
