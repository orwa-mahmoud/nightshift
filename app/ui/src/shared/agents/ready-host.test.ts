import type { AgentInfo } from "@contracts/agents";
import { CONNECTIONS } from "@contracts/agents";
import { agentOf, connectionOf } from "../../../test/agents";
import { describe, expect, it } from "vitest";
import { readyHost } from "./use-agents";

const agent = (host: string, installed: boolean, connection: AgentInfo["connection"]): AgentInfo => agentOf(host, [], { installed, connection });

describe("the agent a new conversation starts with", () => {
  it("is the first installed and connected one, before an agent listed earlier that cannot tell", () => {
    const agents = [agent("antigravity", true, CONNECTIONS.none), agent("claude", false, CONNECTIONS.none), agent("codex", true, CONNECTIONS.subscription)];
    expect(readyHost(["antigravity", "claude", "codex"], agents)).toBe("codex");
    expect(readyHost(["antigravity", "claude"], agents)).toBe("antigravity");
    expect(readyHost(["claude"], agents)).toBe("claude");
    expect(readyHost([], agents)).toBeNull();
  });

  it("is never one whose only connection the person took off", () => {
    const removed = agentOf("claude", [], { connections: [connectionOf("sign-in", { entry: "removed" })] });
    expect(readyHost(["claude", "codex"], [removed, agent("codex", true, CONNECTIONS.none)])).toBe("codex");
    expect(readyHost(["claude"], [removed])).toBeNull();
  });
});
