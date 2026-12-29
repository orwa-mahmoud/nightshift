import type { ActionKind, Receipt } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS, toolNameOf } from "@contracts/catalog";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ActionCatalog, BY_PERSON } from "./catalog";
import { modelContextOf, WEB_MCP_SETTLE_MS, WebMcpRegistration, type WebMcpTool } from "./webmcp";
import { abortReason } from "../../../test/abort";

const place = (path: string) => () => ({ path, theme: null, language: null, dock: null });

const comparable = (receipt: Receipt): Receipt => ({ ...receipt, idempotencyKey: "same" });

class StandIn {
  readonly tools = new Map<string, WebMcpTool>();
  readonly waits: Promise<unknown>[] = [];
  refuse: string | undefined;

  readonly registerTool = vi.fn((tool: WebMcpTool, options?: { signal?: AbortSignal }): Promise<void> => {
    if (options?.signal?.aborted) return Promise.reject(abortReason(options.signal));
    if (tool.name === this.refuse) return Promise.reject(new Error(`refused ${tool.name}`));
    if (this.tools.has(tool.name)) return Promise.reject(new Error(`duplicate ${tool.name}`));
    const remove = (): void => {
      if (this.tools.get(tool.name) === tool) this.tools.delete(tool.name);
    };
    options?.signal?.addEventListener("abort", remove);
    if (options?.signal?.aborted) {
      remove();
      return Promise.reject(abortReason(options.signal));
    }
    this.tools.set(tool.name, tool);
    return Promise.resolve();
  });

  readonly waitForToolsUntil = (promise: Promise<unknown>): void => {
    this.waits.push(promise);
  };

  names(): string[] {
    return [...this.tools.keys()].sort();
  }

  execute(name: string, input: Record<string, unknown>): Promise<Receipt> {
    const tool = this.tools.get(name);
    if (tool === undefined) throw new Error(`no tool ${name}`);
    return tool.execute(input, { signal: new AbortController().signal });
  }
}

const action = (key: string, kind: ActionKind, available: () => boolean = () => true) => ({
  descriptor: {
    key,
    kind,
    description: `${key} for the test`,
    arguments: {
      type: "object" as const,
      properties: {
        side: { type: "string" as const, enum: ["left", "right"], description: "a side" },
        count: { type: "number" as const, minimum: 1, maximum: 3, description: "how many" },
        sure: { type: "boolean" as const, description: "whether" },
      },
      required: ["side"],
      additionalProperties: false as const,
    },
  },
  isAvailable: available,
  run: vi.fn(() => "moved"),
});

describe("the WebMCP door", () => {
  const stops: (() => void)[] = [];
  afterEach(() => {
    for (const stop of stops) stop();
    stops.length = 0;
  });

  const publish = (catalog: ActionCatalog, standin: StandIn, onError = vi.fn()) => {
    const registration = new WebMcpRegistration(catalog, standin, onError);
    stops.push(registration.start());
    return onError;
  };

  it("sees a model context only when it can register a tool", () => {
    expect(modelContextOf(document)).toBeUndefined();
    expect(modelContextOf({ modelContext: {} } as unknown as Document)).toBeUndefined();
    expect(modelContextOf({ modelContext: null } as unknown as Document)).toBeUndefined();
    const context = { registerTool: vi.fn() };
    expect(modelContextOf({ modelContext: context } as unknown as Document)).toBe(context);
  });

  it("registers the available actions, and leaves them when only the screen's revision changes", async () => {
    const catalog = new ActionCatalog();
    const shown = action("dock.move", ACTION_KINDS.preference);
    let available = true;
    catalog.register(shown);
    catalog.register(action("notes.read", ACTION_KINDS.read, () => available));
    catalog.register({
      descriptor: { key: "shift.stop", kind: ACTION_KINDS.destructive, description: "Stop the shift.", arguments: NO_ARGUMENTS },
      run: vi.fn(),
    });
    catalog.setStateSource(place("/"));
    const standin = new StandIn();
    publish(catalog, standin);
    await expect.poll(() => standin.names(), { timeout: 3000 }).toEqual(["dock_move", "notes_read", "shift_stop"]);

    const dock = standin.tools.get("dock_move");
    expect(dock?.description).toBe(
      "dock.move for the test Returns a receipt; pass its state.revision as expectedRevision on the next call.",
    );
    expect(dock?.annotations).toBeUndefined();
    expect(dock?.inputSchema.required).toEqual(["side"]);
    expect(dock?.inputSchema.additionalProperties).toBe(false);
    expect(dock?.inputSchema.properties).toMatchObject({
      side: { type: "string", enum: ["left", "right"], description: "a side" },
      count: { type: "number", minimum: 1, maximum: 3, description: "how many" },
      sure: { type: "boolean", description: "whether" },
      expectedRevision: { type: "number" },
    });
    expect(standin.tools.get("notes_read")?.annotations).toEqual({ readOnlyHint: true });
    expect(standin.tools.get("shift_stop")?.annotations).toEqual({ consequentialHint: true });
    expect(standin.tools.get("shift_stop")?.inputSchema.required).toEqual([]);
    expect(standin.waits).toHaveLength(1);
    await standin.waits[0];

    const calls = standin.registerTool.mock.calls.length;
    catalog.setStateSource(place("/settings"));
    await new Promise((resolve) => setTimeout(resolve, WEB_MCP_SETTLE_MS + 150));
    expect(standin.registerTool).toHaveBeenCalledTimes(calls);
    expect(standin.waits).toHaveLength(1);
    expect(standin.names()).toEqual(["dock_move", "notes_read", "shift_stop"]);

    available = false;
    catalog.setStateSource(place("/elsewhere"));
    await expect.poll(() => standin.names(), { timeout: 3000 }).toEqual(["dock_move", "shift_stop"]);
    expect(standin.names()).toEqual(catalog.list().map((entry) => toolNameOf(entry.key)).sort());
  });

  it("returns the same receipt as a click, and refuses a call planned against an older revision", async () => {
    const catalog = new ActionCatalog();
    const defined = action("dock.move", ACTION_KINDS.preference);
    catalog.register(defined);
    catalog.setStateSource(place("/"));
    const standin = new StandIn();
    publish(catalog, standin);
    await expect.poll(() => standin.names()).toEqual(["dock_move"]);

    const revision = catalog.state().revision;
    const fromTool = await standin.execute("dock_move", { side: "left", count: 2, sure: true, expectedRevision: revision });
    const fromClick = await catalog.execute({
      key: "dock.move",
      args: { side: "left", count: 2, sure: true },
      idempotencyKey: "click-1",
    });
    expect(fromTool.status).toBe("executed");
    expect(comparable(fromTool)).toEqual(comparable(fromClick));
    expect(defined.run).toHaveBeenCalledTimes(2);
    expect(defined.run).toHaveBeenCalledWith({ side: "left", count: 2, sure: true }, expect.any(AbortSignal), BY_PERSON, false);

    catalog.setStateSource(place("/settings"));
    const staleTool = await standin.execute("dock_move", { side: "left", expectedRevision: revision });
    const staleClick = await catalog.execute({
      key: "dock.move",
      args: { side: "left" },
      expectedRevision: revision,
      idempotencyKey: "click-stale",
    });
    expect(staleTool.status).toBe("stale");
    expect(staleTool.state.path).toBe("/settings");
    expect(comparable(staleTool)).toEqual(comparable(staleClick));
    expect(defined.run).toHaveBeenCalledTimes(2);
  });

  it("holds a write for approval and returns that same receipt", async () => {
    const catalog = new ActionCatalog();
    catalog.register(action("decision.answer", ACTION_KINDS.write));
    const standin = new StandIn();
    publish(catalog, standin);
    await expect.poll(() => standin.names()).toEqual(["decision_answer"]);
    const fromTool = await standin.execute("decision_answer", { side: "left" });
    const fromClick = await catalog.execute({ key: "decision.answer", args: { side: "left" }, idempotencyKey: "click-write" });
    expect(fromTool.status).toBe("awaiting-approval");
    expect(comparable(fromTool)).toEqual(comparable(fromClick));
  });

  it("reports a tool the browser refuses and still registers the rest", async () => {
    const catalog = new ActionCatalog();
    catalog.register(action("dock.move", ACTION_KINDS.preference));
    catalog.register(action("bad.one", ACTION_KINDS.preference));
    const standin = new StandIn();
    standin.refuse = "bad_one";
    const onError = publish(catalog, standin);
    await expect.poll(() => standin.names()).toEqual(["dock_move"]);
    expect(onError).toHaveBeenCalledWith(expect.objectContaining({ message: "refused bad_one" }));
  });

  it("registers when the browser cannot be asked to wait", async () => {
    const catalog = new ActionCatalog();
    catalog.register(action("dock.move", ACTION_KINDS.preference));
    const standin = new StandIn();
    const registration = new WebMcpRegistration(catalog, { registerTool: standin.registerTool }, vi.fn());
    stops.push(registration.start());
    await expect.poll(() => standin.names()).toEqual(["dock_move"]);
    expect(standin.waits).toHaveLength(0);
  });
});
