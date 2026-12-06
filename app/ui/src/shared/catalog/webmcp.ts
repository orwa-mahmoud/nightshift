import type { ActionDescriptor, ActionKind, ArgumentField, ArgumentSchema, Receipt } from "@contracts/catalog";
import { ACTION_KINDS, toolNameOf } from "@contracts/catalog";
import type { ActionCatalog } from "./catalog";

/**
 * How long a burst of catalog changes settles before the tools are replaced. A screen registers
 * its actions one at a time, and the draft rejects a second tool of the same name, so the set is
 * published once.
 */
export const WEB_MCP_SETTLE_MS = 200;

/** What the page needs from the browser. The draft hangs this off `document.modelContext`. */
export interface WebMcpModelContext {
  registerTool(tool: WebMcpTool, options?: { readonly signal?: AbortSignal }): Promise<unknown>;
  /** Asks agents to wait until the promise settles before reading the page's tools. */
  waitForToolsUntil?(promise: Promise<unknown>): void;
}

export interface WebMcpExecuteOptions {
  readonly signal: AbortSignal;
}

export interface WebMcpInputSchema {
  readonly type: "object";
  readonly properties: Readonly<Record<string, unknown>>;
  readonly required: readonly string[];
  readonly additionalProperties: false;
}

export interface WebMcpAnnotations {
  readonly readOnlyHint?: boolean;
  readonly consequentialHint?: boolean;
}

/** One catalog action as a WebMCP tool. `execute` returns the catalog's own receipt. */
export interface WebMcpTool {
  readonly name: string;
  readonly description: string;
  readonly inputSchema: WebMcpInputSchema;
  readonly annotations?: WebMcpAnnotations;
  execute(input: unknown, options: WebMcpExecuteOptions): Promise<Receipt>;
}

const REVISION_ARGUMENT = "expectedRevision";

let calls = 0;
const callId = (key: string): string => {
  calls += 1;
  return `webmcp-${key}-${String(calls)}`;
};

const fieldSchema = (field: ArgumentField): Record<string, unknown> => {
  if (field.type === "string") {
    return {
      type: "string",
      description: field.description,
      ...(field.enum === undefined ? {} : { enum: [...field.enum] }),
    };
  }
  if (field.type === "number") {
    return {
      type: "number",
      description: field.description,
      ...(field.minimum === undefined ? {} : { minimum: field.minimum }),
      ...(field.maximum === undefined ? {} : { maximum: field.maximum }),
    };
  }
  return { type: "boolean", description: field.description };
};

/** The action's arguments, plus the catalog revision the call was planned against. */
/** A nested schema the action's owner checks, with the revision argument every tool takes added. */
export const withRevision = (schema: unknown): WebMcpInputSchema => {
  const base = typeof schema === "object" && schema !== null ? (schema as { properties?: Record<string, unknown>; required?: unknown }) : {};
  return {
    type: "object",
    properties: {
      ...base.properties,
      [REVISION_ARGUMENT]: { type: "number", description: "The revision this call was planned against, from the last receipt. An older one is refused." },
    },
    required: Array.isArray(base.required) ? base.required.filter((name): name is string => typeof name === "string") : [],
    additionalProperties: false,
  };
};

/** The schema an agent sees for an action: its flat arguments, or its own nested schema. */
export const schemaFor = (descriptor: ActionDescriptor): WebMcpInputSchema =>
  descriptor.jsonSchema === undefined ? inputSchemaOf(descriptor.arguments) : withRevision(descriptor.jsonSchema);

export const inputSchemaOf = (schema: ArgumentSchema): WebMcpInputSchema => {
  const properties: Record<string, unknown> = Object.fromEntries(
    Object.entries(schema.properties).map(([name, field]) => [name, fieldSchema(field)]),
  );
  if (!(REVISION_ARGUMENT in properties)) {
    properties[REVISION_ARGUMENT] = {
      type: "number",
      description: "The revision this call was planned against, from the last receipt. An older one is refused.",
    };
  }
  return { type: "object", properties, required: [...schema.required], additionalProperties: false };
};

/** Reads may be called freely. A write or a destructive action is marked as consequential. */
export const annotationsOf = (kind: ActionKind): WebMcpAnnotations | undefined => {
  if (kind === ACTION_KINDS.read) return { readOnlyHint: true };
  if (kind === ACTION_KINDS.write || kind === ACTION_KINDS.destructive) return { consequentialHint: true };
  return undefined;
};

const descriptionOf = (descriptor: ActionDescriptor): string =>
  `${descriptor.description} Returns a receipt; pass its state.revision as expectedRevision on the next call.`;

const fingerprintOf = (descriptors: readonly ActionDescriptor[]): string =>
  JSON.stringify(
    descriptors.map((descriptor) => ({
      name: toolNameOf(descriptor.key),
      description: descriptionOf(descriptor),
      inputSchema: schemaFor(descriptor),
      annotations: annotationsOf(descriptor.kind) ?? null,
    })),
  );

const recordOf = (input: unknown): Record<string, unknown> => {
  if (typeof input !== "object" || input === null || Array.isArray(input)) return {};
  return { ...input };
};

/**
 * The browser's model context, when it has one. Anything else — the property missing, or present
 * without `registerTool` — means this browser has no WebMCP, and the page registers nothing.
 */
export const modelContextOf = (doc: Document): WebMcpModelContext | undefined => {
  const candidate: unknown = Reflect.get(doc, "modelContext");
  if (typeof candidate !== "object" || candidate === null || !("registerTool" in candidate)) return undefined;
  return typeof candidate.registerTool === "function" ? (candidate as WebMcpModelContext) : undefined;
};

/**
 * Publishes the catalog's available actions as WebMCP tools. The draft removes a tool by aborting
 * the signal it was registered with, so a new list aborts the previous signal and registers again.
 * Agents are asked to wait while that settles, when the browser offers the method.
 */
export class WebMcpRegistration {
  #timer: ReturnType<typeof setTimeout> | undefined;
  #generation = 0;
  #controller: AbortController | undefined;
  #published = "";
  #publishing: string | undefined;
  #resolvePending: (() => void) | undefined;

  constructor(
    private readonly catalog: ActionCatalog,
    private readonly context: WebMcpModelContext,
    private readonly onError: (error: unknown) => void,
  ) {}

  /** Registers the current actions, and again whenever the available set changes. */
  start(): () => void {
    const unsubscribe = this.catalog.subscribe(() => { this.#schedule(); });
    this.#schedule();
    return () => {
      unsubscribe();
      this.#cancel();
    };
  }

  #schedule(): void {
    // A click changes the revision and nothing else. The tools stay, and agents are not asked to wait.
    if (fingerprintOf(this.#descriptors()) === this.#published && this.#publishing === undefined) {
      if (this.#timer !== undefined) clearTimeout(this.#timer);
      this.#timer = undefined;
      this.#settleWait();
      return;
    }
    if (this.#timer !== undefined) clearTimeout(this.#timer);
    this.#armWait();
    this.#timer = setTimeout(() => {
      this.#timer = undefined;
      void this.#apply().finally(() => { this.#settleWait(); });
    }, WEB_MCP_SETTLE_MS);
  }

  #armWait(): void {
    if (this.#resolvePending !== undefined) return;
    const waiting = new Promise<void>((resolve) => {
      this.#resolvePending = resolve;
    });
    const context = this.context;
    if (context.waitForToolsUntil === undefined) return;
    try {
      context.waitForToolsUntil(waiting);
    } catch (error) {
      this.onError(error);
    }
  }

  #settleWait(): void {
    if (this.#timer !== undefined) return;
    this.#resolvePending?.();
    this.#resolvePending = undefined;
  }

  #cancel(): void {
    if (this.#timer !== undefined) clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#generation += 1;
    this.#controller?.abort();
    this.#controller = undefined;
    this.#publishing = undefined;
    this.#resolvePending?.();
    this.#resolvePending = undefined;
  }

  #descriptors(): ActionDescriptor[] {
    return this.catalog.list().flatMap((entry) => {
      const descriptor = this.catalog.describe(entry.key);
      return descriptor === undefined ? [] : [descriptor];
    });
  }

  #tool(descriptor: ActionDescriptor): WebMcpTool {
    const annotations = annotationsOf(descriptor.kind);
    return {
      name: toolNameOf(descriptor.key),
      description: descriptionOf(descriptor),
      inputSchema: schemaFor(descriptor),
      ...(annotations === undefined ? {} : { annotations }),
      execute: (input, options) => this.#call(descriptor.key, input, options),
    };
  }

  async #call(key: string, input: unknown, options: WebMcpExecuteOptions): Promise<Receipt> {
    if (options.signal.aborted) {
      const reason: unknown = options.signal.reason;
      throw reason instanceof Error ? reason : new DOMException("The call was cancelled.", "AbortError");
    }
    const record = recordOf(input);
    const revision = record[REVISION_ARGUMENT];
    const args = Object.fromEntries(Object.entries(record).filter(([name]) => name !== REVISION_ARGUMENT));
    return this.catalog.execute({
      key,
      args,
      idempotencyKey: callId(key),
      ...(typeof revision === "number" && Number.isFinite(revision) ? { expectedRevision: revision } : {}),
    });
  }

  async #apply(): Promise<void> {
    const descriptors = this.#descriptors();
    const fingerprint = fingerprintOf(descriptors);
    if (fingerprint === this.#published || fingerprint === this.#publishing) return;
    this.#publishing = fingerprint;
    const generation = ++this.#generation;
    this.#controller?.abort();
    const controller = new AbortController();
    this.#controller = controller;
    try {
      for (const descriptor of descriptors) {
        if (generation !== this.#generation) return;
        try {
          await this.context.registerTool(this.#tool(descriptor), { signal: controller.signal });
        } catch (error) {
          if (generation !== this.#generation || controller.signal.aborted) return;
          this.onError(error);
        }
      }
      if (generation !== this.#generation) return;
      // The screen moved while these tools were registered; publish that list instead of this one.
      if (fingerprintOf(this.#descriptors()) !== fingerprint) {
        this.#publishing = undefined;
        this.#schedule();
        return;
      }
      this.#published = fingerprint;
    } finally {
      if (this.#publishing === fingerprint) this.#publishing = undefined;
    }
  }
}
