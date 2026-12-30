import type { ActionKind } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { describe, expect, it, vi } from "vitest";
import { ActionCatalog, BY_PERSON } from "./catalog";

const action = (key: string, kind: ActionKind, run = vi.fn()) => ({
  descriptor: {
    key,
    kind,
    description: `${key} for the test`,
    arguments: {
      type: "object" as const,
      properties: { side: { type: "string" as const, enum: ["left", "right"], description: "a side" } },
      required: ["side"],
      additionalProperties: false as const,
    },
  },
  run,
});

const place = (path: string) => () => ({ path, theme: null, language: null, dock: null });

describe("the action catalog", () => {
  it("lists and describes only what is available now", () => {
    const catalog = new ActionCatalog();
    catalog.register(action("dock.move", ACTION_KINDS.preference));
    catalog.register({ descriptor: { key: "background.set", kind: ACTION_KINDS.navigate, description: "x", arguments: NO_ARGUMENTS }, isAvailable: () => false, run: vi.fn() });
    expect(catalog.list().map((entry) => entry.key)).toEqual(["dock.move"]);
    expect(catalog.describe("background.set")).toBeUndefined();
    expect(catalog.describe("dock.move")?.arguments.required).toEqual(["side"]);
  });

  it("refuses unknown actions and wrong arguments, naming the field", async () => {
    const catalog = new ActionCatalog();
    catalog.register(action("dock.move", ACTION_KINDS.preference));
    expect((await catalog.execute({ key: "nope", args: {}, idempotencyKey: "a" })).reason).toBe("unknown-action");
    const wrong = await catalog.execute({ key: "dock.move", args: { side: "middle" }, idempotencyKey: "b" });
    expect(wrong).toMatchObject({ status: "rejected", reason: "invalid-arguments", detail: "side must be one of left, right" });
    const extra = await catalog.execute({ key: "dock.move", args: { side: "left", colour: "red" }, idempotencyKey: "c" });
    expect(extra.detail).toBe("colour is not an argument of this action");
  });

  it("refuses a call planned against an older revision and says where things are now", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    catalog.register(action("dock.move", ACTION_KINDS.preference, run));
    catalog.setStateSource(place("/"));
    const before = catalog.state().revision;
    catalog.setStateSource(place("/settings"));
    const receipt = await catalog.execute({ key: "dock.move", args: { side: "left" }, expectedRevision: before, idempotencyKey: "s" });
    expect(receipt.status).toBe("stale");
    expect(receipt.state).toMatchObject({ revision: before + 1, path: "/settings" });
    expect(run).not.toHaveBeenCalled();
  });

  it("sends a call that cannot work back to the agent, never to the person", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    const jsonSchema = {
      type: "object",
      properties: { projectId: { type: "string" }, priority: { type: "string" }, tags: { type: "array", items: { type: "string" } } },
      required: ["projectId"],
      additionalProperties: false,
    };
    catalog.register({ descriptor: { key: "draft.save", kind: ACTION_KINDS.write, description: "x", arguments: NO_ARGUMENTS, jsonSchema }, run });
    const detailOf = async (args: Readonly<Record<string, unknown>>) => (await catalog.execute({ key: "draft.save", args, idempotencyKey: "same" })).detail;
    expect(await detailOf({ priority: "high" })).toBe("projectId is required");
    expect(await detailOf({ projectId: "p", priority: 3 })).toBe("priority must be text");
    expect(await detailOf({ projectId: "p", tags: ["ux", 4] })).toBe("tags[1] must be text");
    expect(await detailOf({ projectId: "p", urgency: "high" })).toBe("urgency is not an argument of this action");
    expect(catalog.pending()).toEqual([]);
    expect((await catalog.execute({ key: "draft.save", args: { projectId: "p", priority: "high" }, idempotencyKey: "same" })).status).toBe("awaiting-approval");
    expect(run).not.toHaveBeenCalled();
  });

  it("runs the same idempotency key once", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    catalog.register(action("dock.move", ACTION_KINDS.preference, run));
    const first = await catalog.execute({ key: "dock.move", args: { side: "left" }, idempotencyKey: "same" });
    const second = await catalog.execute({ key: "dock.move", args: { side: "left" }, idempotencyKey: "same" });
    expect(run).toHaveBeenCalledTimes(1);
    expect(second).toBe(first);
  });

  it("holds a write for the person's approval, then runs it once they allow it", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn(() => "answered");
    catalog.register(action("decision.answer", ACTION_KINDS.write, run));
    const waiting = await catalog.execute({ key: "decision.answer", args: { side: "left" }, idempotencyKey: "w" });
    expect(waiting.status).toBe("awaiting-approval");
    expect(run).not.toHaveBeenCalled();
    expect(catalog.pending().map((entry) => entry.call.idempotencyKey)).toEqual(["w"]);
    const done = await catalog.decide("w", true);
    expect(done).toMatchObject({ status: "executed", result: "answered" });
    expect(catalog.receipt("w")).toBe(done);
    expect(catalog.pending()).toEqual([]);
  });

  it("records a declined write as rejected and never runs it", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    catalog.register(action("shift.stop", ACTION_KINDS.destructive, run));
    await catalog.execute({ key: "shift.stop", args: { side: "left" }, idempotencyKey: "d" });
    expect(await catalog.decide("d", false)).toMatchObject({ status: "rejected", reason: "declined-by-person" });
    expect(run).not.toHaveBeenCalled();
  });

  it("reports a failing action as failed with its message, and logs it", async () => {
    const onError = vi.fn();
    const catalog = new ActionCatalog(undefined, onError);
    catalog.register(action("dock.move", ACTION_KINDS.preference, vi.fn(() => {
      throw new Error("the settings file is read-only");
    })));
    const receipt = await catalog.execute({ key: "dock.move", args: { side: "left" }, idempotencyKey: "f" });
    expect(receipt).toMatchObject({ status: "failed", reason: "error", detail: "the settings file is read-only" });
    expect(onError).toHaveBeenCalledWith(expect.any(Error), "dock.move");
  });

  it("runs the person's own click without asking, and still asks an agent", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    catalog.register(action("shift.message", ACTION_KINDS.write, run));
    expect((await catalog.execute({ key: "shift.message", args: { side: "left" }, idempotencyKey: "agent" })).status).toBe("awaiting-approval");
    expect(run).not.toHaveBeenCalled();
    expect((await catalog.execute({ key: "shift.message", args: { side: "left" }, idempotencyKey: "click", byPerson: true })).status).toBe("executed");
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("passes nested arguments through to an action that checks its own", async () => {
    const catalog = new ActionCatalog();
    const run = vi.fn();
    const jsonSchema = { type: "object", properties: { filters: { type: "array" } } };
    catalog.register({ descriptor: { key: "table.runs.view.set", kind: ACTION_KINDS.navigate, description: "x", arguments: NO_ARGUMENTS, jsonSchema }, run });
    const args = { filters: [{ column: "state", value: "armed" }] };
    expect((await catalog.execute({ key: "table.runs.view.set", args, idempotencyKey: "n" })).status).toBe("executed");
    expect(run).toHaveBeenCalledWith(args, expect.any(AbortSignal), BY_PERSON, false);
    expect(catalog.describe("table.runs.view.set")?.jsonSchema).toEqual(jsonSchema);
  });

  it("answers a change that shows nothing in good time when the browser slows the tab's timers", async () => {
    const slowed = globalThis.setTimeout;
    vi.stubGlobal("setTimeout", (work: () => void, ms = 0) => slowed(work, Math.max(ms, 200)));
    try {
      const catalog = new ActionCatalog();
      catalog.register(action("shift.stop", ACTION_KINDS.destructive));
      const asked = performance.now();
      const receipt = await catalog.execute({ key: "shift.stop", args: { side: "left" }, idempotencyKey: "hidden", byPerson: true });
      expect(receipt.status).toBe("executed");
      expect(performance.now() - asked).toBeLessThan(2_000);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
