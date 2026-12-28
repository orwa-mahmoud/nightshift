import { describe, expect, it } from "vitest";
import { modelColourOf, modelNameOf } from "./models";

describe("a model's name and colour", () => {
  it("reads every spelling of one model as that model, and a missing one as none", () => {
    expect(modelNameOf("claude-opus-5-5")).toBe("Opus 5.5");
    expect(modelNameOf("Grok-4.7-256K-Extra-High")).toBe(modelNameOf("grok-4.7-xhigh"));
    expect(modelNameOf("gpt-6.2-sol")).toBe("GPT 6.2");
    expect(modelNameOf("claude-haiku-4-5-20251001")).toBe("Haiku 4.5");
    expect(modelNameOf("-")).toBeNull();
    expect(modelNameOf("claude/opus")).toBe("Opus");
    expect(modelNameOf("claude/claude")).toBeNull();
    expect(modelNameOf("claude/<synthetic>+claude/claude-opus-5-5")).toBe("Opus 5.5");
  });

  it("names each model of a session that changed its model, and one spelled two ways once", () => {
    expect(modelNameOf("claude/claude-opus-5-5+cursor/grok-4.7-xhigh")).toBe("Opus 5.5 + Grok 4.7");
    expect(modelNameOf("cursor/grok-4.7-xhigh+cursor/grok-4.7-xhigh-fast")).toBe("Grok 4.7");
  });

  it("takes the colour of the longest family the plugin's table names", () => {
    expect(modelColourOf("claude-opus-5-5")).toBe("#D97757");
    expect(modelColourOf("Grok-4.7-256K-Extra-High")).toBe("#3B82C4");
    expect(modelColourOf("some-new-model")).toBe("#6B7280");
  });
});
