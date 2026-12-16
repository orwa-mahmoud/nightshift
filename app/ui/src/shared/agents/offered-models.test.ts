import { describe, expect, it } from "vitest";
import { modelOf } from "../../../test/agents";
import { offeredOf, seatOffered } from "./offered-models";

const OFFERED = {
  cursor: { takesEffort: false, models: [modelOf("auto"), ...["low", "high", "xhigh"].map((effort) => modelOf(`grok-4.7-${effort}`, { carriedEffort: effort }))] },
  codex: { takesEffort: true, models: [modelOf("gpt-6.2-sol", { efforts: ["low", "high"] }), modelOf("gpt-new")] },
};

describe("what agents offer, told to another agent", () => {
  it("names a model once with its efforts, however many ids it has", () => {
    expect(offeredOf(OFFERED)).toEqual({ cursor: [{ model: "auto", efforts: [] }, { model: "grok-4.7", efforts: ["low", "high", "xhigh"] }], codex: [{ model: "gpt-6.2-sol", efforts: ["low", "high"] }, { model: "gpt-new", efforts: [] }] });
  });

  it("reads a model and an effort as the id or the option its command line takes", () => {
    expect(seatOffered(OFFERED, { host: "cursor", model: "grok-4.7", effort: "low" })).toEqual({ host: "cursor", model: "grok-4.7-low" });
    expect(seatOffered(OFFERED, { host: "cursor", model: "grok-4.7-low" })).toEqual({ host: "cursor", model: "grok-4.7-low" });
    expect(seatOffered(OFFERED, { host: "codex", model: "gpt-6.2-sol", effort: "low" })).toEqual({ host: "codex", model: "gpt-6.2-sol", effort: "low" });
    expect(seatOffered(OFFERED, { host: "codex" })).toEqual({ host: "codex" });
  });

  it("lets an effort through when the agent takes one and does not say which", () => {
    expect(seatOffered(OFFERED, { host: "codex", model: "gpt-new", effort: "high" })).toEqual({ host: "codex", model: "gpt-new", effort: "high" });
    expect(seatOffered(OFFERED, { host: "cursor", model: "auto", effort: "high" })).toBeNull();
  });

  it("takes no model, effort or agent that is not offered", () => {
    expect(seatOffered(OFFERED, { host: "cursor", model: "grok-4.7", effort: "max" })).toBeNull();
    expect(seatOffered(OFFERED, { host: "codex", model: "opus" })).toBeNull();
    expect(seatOffered(OFFERED, { host: "claude", model: "opus" })).toBeNull();
  });
});
