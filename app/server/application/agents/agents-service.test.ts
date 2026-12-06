import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import type { ChatHost } from "../../../contracts/chat.js";
import { parseHostsOutput, versionAtLeast } from "../../domain/agents/hosts-output.js";
import { AgentRequestError, AgentsService, type AgentPorts } from "./agents-service.js";

const SAMPLE = readFileSync(fileURLToPath(new URL("../../../fixtures/agents/ns-hosts.txt", import.meta.url)), "utf8");

const ports = (overrides: Partial<AgentPorts> = {}) => {
  const keys = new Map<ChatHost, string>();
  const base: AgentPorts = {
    readHost: (host) => Promise.resolve(parseHostsOutput(SAMPLE).find((fact) => fact.host === host) ?? null),
    pluginOf: (host) => Promise.resolve(host === "claude" ? { installed: true, version: "0.53.0" } : host === "codex" ? { installed: true, version: "0.40.1" } : { installed: false, version: null }),
    canInstallPlugin: (host) => host === "claude" || host === "codex",
    installPlugin: vi.fn(() => Promise.resolve()),
    keychainAvailable: () => true,
    readKey: (host) => keys.get(host) ?? null,
    saveKey: (host, key) => void keys.set(host, key),
    removeKey: (host) => void keys.delete(host),
  };
  return { ...base, ...overrides };
};

describe("ns hosts output", () => {
  it("reads every host, its sign-in and its models, leaving out the bare default", () => {
    const hosts = parseHostsOutput(SAMPLE);
    expect(hosts.map((host) => [host.host, host.cli, host.installed, host.signedIn])).toEqual([
      ["antigravity", "agy", true, "unknown"],
      ["claude", "claude", true, "yes"],
      ["codex", "codex", true, "yes"],
      ["cursor", "agent", true, "yes"],
    ]);
    expect(hosts.find((host) => host.host === "claude")?.models).toEqual([]);
    expect(hosts.find((host) => host.host === "cursor")?.models.slice(0, 2)).toEqual(["auto", "gpt-5.3-codex-low"]);
  });

  it("compares dotted versions", () => {
    expect(versionAtLeast("0.53.0", "0.53.0")).toBe(true);
    expect(versionAtLeast("0.54.1", "0.53.0")).toBe(true);
    expect(versionAtLeast("0.40.1", "0.53.0")).toBe(false);
  });
});

describe("the agents", () => {
  it("reads each agent on its own, with how it is connected and its plugin", async () => {
    const readHost = vi.fn(ports().readHost);
    const service = new AgentsService(ports({ readHost }));
    expect(service.overview()).toEqual({ hosts: ["claude", "codex", "cursor", "antigravity"], keychainAvailable: true });
    expect(await service.agent("claude")).toMatchObject({ connection: "subscription", plugin: { installed: true, compatible: true, installable: true } });
    expect(readHost.mock.calls).toEqual([["claude"]]);
    expect((await service.agent("codex")).plugin).toMatchObject({ installed: true, compatible: false });
    expect((await service.agent("cursor")).plugin).toMatchObject({ installed: false, installable: false });
    expect((await service.agent("antigravity")).connection).toBe("none");
    await expect(service.agent("robot")).rejects.toThrow(/no agent called robot/);
  });

  it("answers a fast agent while a slow one is still being read", async () => {
    let releaseCursor: (() => void) | undefined;
    const cursorRead = new Promise<void>((resolve) => {
      releaseCursor = resolve;
    });
    const base = ports();
    const service = new AgentsService(
      ports({
        readHost: async (host) => {
          if (host === "cursor") await cursorRead;
          return base.readHost(host);
        },
      }),
    );
    const cursor = service.agent("cursor");
    expect((await service.agent("codex")).installed).toBe(true);
    releaseCursor?.();
    expect((await cursor).installed).toBe(true);
  });

  it("keeps a key only in the keychain, hands it only to its own agent, and forgets it on removal", async () => {
    const service = new AgentsService(ports());
    const saved = await service.saveKey("codex", "  sk-test-0123456789  ");
    expect(saved.connection).toBe("api-key");
    expect(JSON.stringify(saved)).not.toContain("sk-test-0123456789");
    expect(service.environmentFor("codex")).toEqual({ CODEX_API_KEY: "sk-test-0123456789" });
    expect(service.environmentFor("claude")).toEqual({});
    await service.removeKey("codex");
    expect(service.environmentFor("codex")).toEqual({});
  });

  it("refuses a key that is not one line, an unknown agent, and any key without a keychain", async () => {
    await expect(new AgentsService(ports()).saveKey("claude", "two words here")).rejects.toThrow(AgentRequestError);
    await expect(new AgentsService(ports()).saveKey("robot", "sk-0123456789")).rejects.toThrow(/no agent called robot/);
    await expect(new AgentsService(ports({ keychainAvailable: () => false })).saveKey("claude", "sk-0123456789")).rejects.toThrow(/no keychain/);
  });

  it("installs with the agent's own commands, updates an installed plugin, and refuses where only the agent's app can", async () => {
    const installPlugin = vi.fn(() => Promise.resolve());
    const service = new AgentsService(ports({ installPlugin }));
    await service.installPlugin("codex");
    expect(installPlugin).toHaveBeenCalledWith("codex", true);
    await expect(service.installPlugin("cursor")).rejects.toThrow(/follow its guide/);
  });
});
