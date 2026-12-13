import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { MODEL_WINDOWS, checkModelWindows, modelWindowOf } from "../contracts/model-windows.js";

const hostsToday = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "fixtures/hosts-2026-12-13.txt"), "utf8");

describe("a model's context window", () => {
  it("reads a listed model from its row, including an effort suffix, and a made-up model as unknown", () => {
    expect(modelWindowOf("claude-opus-5-5-xhigh-fast")).toMatchObject({ provider: "Anthropic", model: "claude-opus-5-5", tokens: 1_000_000 });
    expect(modelWindowOf("gpt-5.4-mini-high")).toMatchObject({ model: "gpt-5.4-mini", tokens: 400_000 });
    expect(modelWindowOf("gpt-5.4")).toMatchObject({ model: "gpt-5.4", tokens: 1_050_000 });
    expect(modelWindowOf("grok-4.7-xhigh")).toMatchObject({ tokens: 500_000 });
    expect(modelWindowOf("auto")).toBe("unknown");
    expect(modelWindowOf("cursor-grok-4.5-high")).toBe("unknown");
    expect(modelWindowOf("not-a-real-model")).toBe("unknown");
  });

  it("records a source for every window, and marks a windowless row unknown", () => {
    const models = MODEL_WINDOWS.map((row) => row.model);
    expect(new Set(models).size).toBe(models.length);
    for (const row of MODEL_WINDOWS) {
      if (row.tokens === null) {
        expect(modelWindowOf(row.model)).toBe("unknown");
      } else {
        expect(row.source).toMatch(/^https:\/\//);
        expect(row.tokens).toBeGreaterThan(0);
      }
    }
  });

  it("passes on today's host list, and a listed model with no row is missing", () => {
    const today = checkModelWindows(hostsToday);
    expect(today.length).toBeGreaterThan(0);
    expect(today.filter((row) => row.status === "missing")).toEqual([]);
    expect(today.some((row) => row.status === "recorded")).toBe(true);
    expect(today.some((row) => row.status === "unknown")).toBe(true);
    expect(checkModelWindows("host claude\nmodel default\n")).toEqual([]);
    expect(checkModelWindows("host cursor\ninstalled not installed\nmodel\n")).toEqual([]);
    expect(checkModelWindows("host cursor\nmodel not-a-real-model\n")).toEqual([{ host: "cursor", model: "not-a-real-model", status: "missing" }]);
  });
});
