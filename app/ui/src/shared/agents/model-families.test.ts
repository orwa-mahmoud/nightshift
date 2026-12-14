import { describe, expect, it } from "vitest";
import { modelOf } from "../../../test/agents";
import { familiesOf, startingMember } from "./model-families";

describe("an agent's models grouped by model", () => {
  it("gathers the ids that differ only by effort, named by the words they share", () => {
    const families = familiesOf([
      modelOf("gpt-5.3-codex-low", { label: "Codex 5.3 Low", carriedEffort: "low" }),
      modelOf("gpt-5.3-codex", { label: "Codex 5.3" }),
      modelOf("gpt-5.3-codex-xhigh-fast", { label: "Codex 5.3 Extra High Fast", carriedEffort: "xhigh-fast" }),
      modelOf("gpt-5.6-sol-high", { label: "GPT-5.6 Sol 1M High", carriedEffort: "high" }),
      modelOf("gpt-5.6-sol-xhigh", { label: "GPT-5.6 Sol 1M Extra High", carriedEffort: "xhigh" }),
      modelOf("composer-2.5", { label: "Composer 2.5" }),
      modelOf("claude-opus-5-thinking-high", { label: "Claude Opus 5 1M Thinking", carriedEffort: "high" }),
      modelOf("claude-opus-5-thinking-max", { label: "Claude Opus 5 1M Max Thinking", carriedEffort: "max" }),
      modelOf("claude-opus-5-low", { label: "Claude Opus 5 1M Low", carriedEffort: "low" }),
      modelOf("claude-opus-5-high", { label: "Claude Opus 5 1M", carriedEffort: "high" }),
    ]);
    expect(families.map((family) => [family.id, family.label, family.members.map((member) => member.carriedEffort)])).toEqual([
      ["gpt-5.3-codex", "Codex 5.3", ["low", null, "xhigh-fast"]],
      ["gpt-5.6-sol", "GPT-5.6 Sol 1M", ["high", "xhigh"]],
      ["composer-2.5", "Composer 2.5", [null]],
      ["claude-opus-5-thinking", "Claude Opus 5 1M Thinking", ["high", "max"]],
      ["claude-opus-5", "Claude Opus 5 1M", ["low", "high"]],
    ]);
    expect(families.map((family) => startingMember(family)?.id)).toEqual(["gpt-5.3-codex", "gpt-5.6-sol-high", "composer-2.5", "claude-opus-5-thinking-high", "claude-opus-5-low"]);
  });
});
