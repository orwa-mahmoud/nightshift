import { describe, expect, it } from "vitest";
import { agentOf, connectionOf, modelOf } from "../../../test/agents";
import { askedSeat } from "./use-seat-asked";

const codex = agentOf("codex", [], { connections: [connectionOf("sign-in", { models: [modelOf("gpt-6.2-sol", { efforts: ["low", "high"] })] })] });
const cursor = agentOf("cursor", [], {
  connections: [connectionOf("sign-in", { models: ["low", "high"].map((effort) => modelOf(`grok-4.7-${effort}`, { carriedEffort: effort })) })],
  capabilities: { ...codex.capabilities, chatEffort: "model" },
});
const AGENTS = [codex, cursor];

describe("a seat an agent asks for", () => {
  it("is given as its own agent takes it, on the connection asked for", () => {
    expect(askedSeat(AGENTS, { host: "codex", connection: "sign-in", model: "gpt-6.2-sol", effort: "low" }, "chat")).toEqual({ seat: { host: "codex", connection: "sign-in", model: "gpt-6.2-sol", effort: "low" }, note: null });
    expect(askedSeat(AGENTS, { host: "cursor", model: "grok-4.7", effort: "high" }, "chat")).toEqual({ seat: { host: "cursor", model: "grok-4.7-high" }, note: null });
  });

  it("goes through with a model its agent does not list, and says so", () => {
    const { seat, note } = askedSeat(AGENTS, { host: "codex", model: "gpt-7-early", effort: "high" }, "chat");
    expect(seat).toEqual({ host: "codex", model: "gpt-7-early", effort: "high" });
    expect(note).toContain("codex does not list the model gpt-7-early");
    expect(note).toContain("gpt-6.2-sol");
  });

  it("is refused at an effort its model does not take, with those it does", () => {
    expect(() => askedSeat(AGENTS, { host: "codex", model: "gpt-6.2-sol", effort: "max" }, "chat")).toThrow(/"efforts":\["low","high"\]/);
    expect(() => askedSeat(AGENTS, { host: "cursor", model: "grok-4.7", effort: "max" }, "chat")).toThrow(/"efforts":\["low","high"\]/);
  });

  it("is left to the core when its agent has said nothing yet", () => {
    expect(askedSeat([], { host: "codex", model: "gpt-6.2-sol", effort: "max" }, "chat")).toEqual({ seat: { host: "codex", model: "gpt-6.2-sol", effort: "max" }, note: null });
  });
});
