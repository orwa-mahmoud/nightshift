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
    const run = vi.fn(async () => "");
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
    const probe = pluginProbe("/home/ana", async () => {
      throw new Error("agy plugin list --json failed", { cause: missing });
    });
    expect(await probe.pluginOf("antigravity")).toEqual({ installed: false, version: null });
  });
});
