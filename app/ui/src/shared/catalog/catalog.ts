import type {
  ActionCall,
  ActionDescriptor,
  AppState,
  ApprovalPolicy,
  CatalogEntry,
  Receipt,
  ReceiptReason,
  ReceiptStatus,
} from "@contracts/catalog";
import { ACTION_KINDS, APPROVAL_POLICIES, checkArguments, needsApproval, RECEIPT_REASONS, RECEIPT_STATUSES } from "@contracts/catalog";
import { ApiError } from "../api/client";

/** An action's text argument; one left out reads as empty. */
export const textArgument = (value: unknown): string => (typeof value === "string" ? value : "");

export interface ActionDefinition {
  readonly descriptor: ActionDescriptor;
  /** False while the action makes no sense on the current screen; it then leaves the list. */
  readonly isAvailable?: () => boolean;
  readonly run: (args: Readonly<Record<string, unknown>>) => unknown;
}

export interface PendingApproval {
  readonly call: ActionCall;
  readonly descriptor: ActionDescriptor;
}

type Listener = () => void;

/** How long a receipt waits for what an action changed to reach the screen, in steps. */
const SETTLE_STEP_MS = 10;
const SETTLE_STEPS = 50;
const pause = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/** How many replay ids are remembered; older ones are forgotten first. */
const REMEMBERED_CALLS = 500;

/**
 * The catalog and its executor. Every call is checked against the action's arguments, refused
 * when it was planned against an older revision, run once per idempotency key, held for the
 * person's approval when its kind needs it, and answered with a receipt.
 */
export class ActionCatalog {
  readonly #actions = new Map<string, ActionDefinition>();
  readonly #receipts = new Map<string, Receipt>();
  readonly #pending = new Map<string, PendingApproval>();
  readonly #listeners = new Set<Listener>();
  #revision = 0;
  #fingerprint: string | undefined;
  #stateSource: () => Omit<AppState, "revision"> = () => ({
    path: "/",
    focusMode: false,
    theme: null,
    language: null,
    dock: null,
  });

  constructor(
    private readonly policy: ApprovalPolicy = APPROVAL_POLICIES.writes,
    private readonly onError: (error: unknown, key: string) => void = () => undefined,
  ) {}

  register(definition: ActionDefinition): () => void {
    const key = definition.descriptor.key;
    if (this.#actions.has(key)) throw new Error(`the action ${key} is registered twice`);
    this.#actions.set(key, definition);
    this.#notify();
    return () => {
      if (this.#actions.get(key) === definition) this.#actions.delete(key);
      this.#notify();
    };
  }

  /**
   * Where the app is now. The revision counts changes to it, whoever made them: a click or an
   * agent's call. A call planned against an older revision is refused as stale.
   */
  setStateSource(source: () => Omit<AppState, "revision">): void {
    this.#stateSource = source;
    const fingerprint = JSON.stringify(source());
    if (fingerprint === this.#fingerprint) return;
    if (this.#fingerprint !== undefined) this.#revision += 1;
    this.#fingerprint = fingerprint;
    this.#notify();
  }

  state(): AppState {
    return { revision: this.#revision, ...this.#stateSource() };
  }

  list(): CatalogEntry[] {
    return [...this.#actions.values()]
      .filter((action) => action.isAvailable?.() ?? true)
      .map(({ descriptor }) => ({ key: descriptor.key, kind: descriptor.kind, description: descriptor.description }))
      .sort((a, b) => a.key.localeCompare(b.key));
  }

  describe(key: string): ActionDescriptor | undefined {
    const action = this.#actions.get(key);
    return action !== undefined && (action.isAvailable?.() ?? true) ? action.descriptor : undefined;
  }

  pending(): PendingApproval[] {
    return [...this.#pending.values()];
  }

  receipt(idempotencyKey: string): Receipt | undefined {
    return this.#receipts.get(idempotencyKey);
  }

  subscribe(listener: Listener): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  async execute(call: ActionCall): Promise<Receipt> {
    const seen = this.#receipts.get(call.idempotencyKey);
    if (seen !== undefined) return seen;
    const action = this.#actions.get(call.key);
    if (action === undefined || !(action.isAvailable?.() ?? true)) {
      return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: action === undefined ? RECEIPT_REASONS.unknownAction : RECEIPT_REASONS.notAvailable });
    }
    const problem = action.descriptor.jsonSchema === undefined ? checkArguments(action.descriptor.arguments, call.args) : undefined;
    if (problem !== undefined) return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.invalidArguments, detail: problem });
    if (call.expectedRevision !== undefined && call.expectedRevision !== this.#revision) {
      return this.#answer(call, RECEIPT_STATUSES.stale, { reason: RECEIPT_REASONS.staleRevision });
    }
    if (call.byPerson !== true && needsApproval(action.descriptor.kind, this.policy)) {
      this.#pending.set(call.idempotencyKey, { call, descriptor: action.descriptor });
      return this.#answer(call, RECEIPT_STATUSES.awaitingApproval);
    }
    return this.#run(action, call);
  }

  /** The person's answer to a held call. */
  async decide(idempotencyKey: string, approved: boolean): Promise<Receipt> {
    const waiting = this.#pending.get(idempotencyKey);
    if (waiting === undefined) throw new Error(`no call ${idempotencyKey} is waiting for approval`);
    this.#pending.delete(idempotencyKey);
    if (!approved) return this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.declinedByPerson });
    const action = this.#actions.get(waiting.call.key);
    if (action === undefined) return this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.notAvailable });
    return this.#run(action, waiting.call);
  }

  async #run(action: ActionDefinition, call: ActionCall): Promise<Receipt> {
    try {
      const before = this.#revision;
      const result: unknown = await action.run(call.args);
      // The screen catches up with the action before the receipt says where things are; an action
      // that changes nothing visible is answered after the last step.
      if (action.descriptor.kind !== ACTION_KINDS.read) {
        for (let step = 0; step < SETTLE_STEPS && this.#revision === before; step += 1) await pause(SETTLE_STEP_MS);
      }
      return this.#answer(call, RECEIPT_STATUSES.executed, result === undefined ? {} : { result });
    } catch (error) {
      this.onError(error, call.key);
      return this.#answer(call, RECEIPT_STATUSES.failed, {
        reason: RECEIPT_REASONS.error,
        detail: error instanceof Error ? error.message : String(error),
        ...(error instanceof ApiError ? { code: error.code } : {}),
      });
    }
  }

  #answer(
    call: ActionCall,
    status: ReceiptStatus,
    extra: { reason?: ReceiptReason; detail?: string; code?: string; result?: unknown } = {},
  ): Receipt {
    const receipt: Receipt = { key: call.key, idempotencyKey: call.idempotencyKey, status, ...extra, state: this.state() };
    this.#receipts.delete(call.idempotencyKey);
    this.#receipts.set(call.idempotencyKey, receipt);
    while (this.#receipts.size > REMEMBERED_CALLS) {
      const oldest = this.#receipts.keys().next().value;
      if (oldest === undefined) break;
      this.#receipts.delete(oldest);
    }
    this.#notify();
    return receipt;
  }

  #notify(): void {
    for (const listener of this.#listeners) listener();
  }
}
