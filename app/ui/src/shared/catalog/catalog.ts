import { argumentProblem } from "@contracts/argument-problem";
import type {
  ActionCall,
  ActionDescriptor,
  ActionKind,
  AllowedBy,
  ApprovalMode,
  AppState,
  ApprovalPolicy,
  CatalogEntry,
  Receipt,
  ReceiptReason,
  ReceiptStatus,
} from "@contracts/catalog";
import { ACTION_KINDS, ALLOWED_BY, APPROVAL_MODES, APPROVAL_POLICIES, conversationsNamedBy, needsApproval, projectNamedBy, RECEIPT_REASONS, RECEIPT_STATUSES } from "@contracts/catalog";
import type { AuthorityAnswer, AuthorityRequest, OnBehalf } from "@contracts/delegation";
import { AUTHORITY, REQUESTER } from "@contracts/delegation";
import { ApiError, reasonWords } from "../api/client";
import { Listeners } from "@core/listeners";

export interface ActionDefinition {
  readonly descriptor: ActionDescriptor;
  /** False while the action makes no sense on the current screen; it then leaves the list. */
  readonly isAvailable?: () => boolean;
  /** Only the person's own click runs it; every agent's call to it is refused. */
  readonly personOnly?: boolean;
  /** A call must name the revision it was planned against, so one planned before the screen moved is refused. */
  readonly requiresRevision?: boolean;
  /** The signal aborts when the person takes the call over while it runs; `onBehalf` says who stands behind the call, the person for their own click. `byPerson` is true for that click alone, never for a call nobody is named for. */
  readonly run: (args: Readonly<Record<string, unknown>>, signal: AbortSignal, onBehalf: OnBehalf, byPerson: boolean) => unknown;
}

/** What a receipt says of a refusal by the server: its code, its reason, and what a page words the reason from. */
const refusalOf = (error: ApiError): Pick<Receipt, "code" | "said" | "words"> => {
  const words = reasonWords(error);
  return { code: error.code, ...(error.detail === undefined ? {} : { said: error.detail }), ...(words === undefined ? {} : { words }) };
};

/** A call the person made themselves: nobody acted for them. */
export const BY_PERSON: OnBehalf = { requester: REQUESTER, representative: null, delegation: null, agent: null };

/** Where an agent's call came from: who stands behind it, and the project its session belongs to. */
export interface CallOrigin {
  readonly onBehalf: OnBehalf;
  /** The project the agent's session belongs to; null for the assistant. */
  readonly projectId: string | null;
}

/** Asks the delegations what they decide for one agent's call, now. */
type AuthorityCheck = (request: AuthorityRequest) => Promise<AuthorityAnswer>;

/** With no delegations to consult, every agent's call is asked of the person as the approval policy says. */
const ASK_AS_POLICY: AuthorityCheck = (request) =>
  Promise.resolve({ authority: AUTHORITY.ask, delegation: null, reason: `no delegation is consulted for ${request.action}` });

export interface PendingApproval {
  readonly call: ActionCall;
  readonly descriptor: ActionDescriptor;
  readonly mode: ApprovalMode;
  /** The server forwarded it, and asks the person on every screen; otherwise this page alone holds it. */
  readonly forwarded: boolean;
  /** The agent's session behind it; null for an agent outside the app. */
  readonly origin: CallOrigin | null;
}

/** Where a call that someone acted on stands: waiting its turn, running, or answered. */
export const CALL_STATES = { queued: "queued", running: "running", answered: "answered" } as const;
type CallState = (typeof CALL_STATES)[keyof typeof CALL_STATES];

/** One call an agent made, or one only the person may make, as the history shows it. */
export interface CallRecord {
  readonly idempotencyKey: string;
  readonly key: string;
  readonly kind: ActionKind;
  readonly args: Readonly<Record<string, unknown>>;
  readonly onBehalf: OnBehalf;
  readonly state: CallState;
  /** What the delegations decided for it; null when they were not consulted. */
  readonly authority: AuthorityAnswer | null;
  readonly receipt: Receipt | null;
  readonly at: string;
}

const PERSON_ONLY_DETAIL = "only the person's own click makes this change";
const TAKEN_OVER_DETAIL = "the person took this call over";
/** The refusals that say how to call again: nothing ran and nobody was asked, so the same call may come back corrected. */
const CORRECTABLE: ReadonlySet<ReceiptReason | undefined> = new Set([RECEIPT_REASONS.unknownAction, RECEIPT_REASONS.invalidArguments, RECEIPT_REASONS.staleRevision]);
const isCorrectable = (receipt: Receipt): boolean => CORRECTABLE.has(receipt.reason);
const isWrite = (kind: ActionKind): boolean => kind === ACTION_KINDS.write || kind === ACTION_KINDS.destructive;

/** Who let a call run without asking: a delegation, or what its conversation asks about. */
const allowedBy = (answer: AuthorityAnswer): AllowedBy => (answer.delegation === null ? ALLOWED_BY.setting : ALLOWED_BY.delegation);


/** How long a receipt waits for what an action changed to reach the screen, and how often it looks. */
const SETTLE_STEP_MS = 10;
const SETTLE_MS = 500;
const pause = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/** How many replay ids are remembered; older ones are forgotten first. */
const REMEMBERED_CALLS = 500;

/**
 * The catalog and its executor. Every call is checked against the action's arguments, refused
 * when it was planned against an older revision, run once per idempotency key, held for the
 * person's approval when its kind needs it, and answered with a receipt. A call from an agent's
 * session is put to the delegations when it would run, and again when the person approves it;
 * its writes run one after another, so one waiting its turn is decided when its turn comes.
 */
export class ActionCatalog {
  readonly #actions = new Map<string, ActionDefinition>();
  readonly #receipts = new Map<string, Receipt>();
  readonly #inflight = new Map<string, Promise<Receipt>>();
  readonly #pending = new Map<string, PendingApproval>();
  readonly #running = new Map<string, AbortController>();
  readonly #records = new Map<string, CallRecord>();
  readonly #listeners = new Listeners();
  #history: CallRecord[] = [];
  /** The agents' writes, in the order they came; each waits for the one before it. */
  #writes: Promise<void> = Promise.resolve();
  #authority: AuthorityCheck = ASK_AS_POLICY;
  #revision = 0;
  #fingerprint: string | undefined;
  #stateSource: () => Omit<AppState, "revision"> = () => ({
    path: "/",
    theme: null,
    language: null,
    dock: null,
  });

  constructor(
    private policy: ApprovalPolicy = APPROVAL_POLICIES.writes,
    private readonly onError: (error: unknown, key: string) => void = () => undefined,
  ) {}

  /** Which changes of an agent outside the app the person is asked about first, as they chose; a conversation has its own choice, which its authority follows. */
  setPolicy(policy: ApprovalPolicy): void {
    this.policy = policy;
  }

  /** What decides an agent's call: the delegations the person granted. */
  setAuthority(check: AuthorityCheck): void {
    this.#authority = check;
  }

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

  /** The calls agents made and the person-only changes, newest first; the same list until one changes. */
  history(): readonly CallRecord[] {
    return this.#history;
  }

  receipt(idempotencyKey: string): Receipt | undefined {
    return this.#receipts.get(idempotencyKey);
  }

  readonly subscribe = this.#listeners.subscribe;

  /** Runs a call, or answers how it stands; `origin` names the agent's session behind it, and `forwarded` says the server passed it on. */
  async execute(call: ActionCall, origin?: CallOrigin, forwarded = false): Promise<Receipt> {
    return this.#once(call, () => this.#execute(call, this.#actions.get(call.key), origin, forwarded));
  }

  /** The person's click `call`, to run when its turn comes. What they clicked still runs once they left the page that offers it. */
  clicked(call: ActionCall): () => Promise<Receipt> {
    const offered = this.#actions.get(call.key);
    return () => this.#once(call, () => this.#execute(call, this.#actions.get(call.key) ?? offered, undefined, false));
  }

  /** Answers a call seen before with its receipt, and any other with what `run` answers. */
  async #once(call: ActionCall, run: () => Promise<Receipt>): Promise<Receipt> {
    const seen = this.#receipts.get(call.idempotencyKey);
    if (seen !== undefined && !isCorrectable(seen)) return seen;
    // The same call again while it is still being decided or run is answered with that one's receipt.
    const flying = this.#inflight.get(call.idempotencyKey);
    if (flying !== undefined) return flying;
    const answer = run();
    this.#inflight.set(call.idempotencyKey, answer);
    try {
      return await answer;
    } finally {
      this.#inflight.delete(call.idempotencyKey);
    }
  }

  /**
   * Answers a call that could not be put to the catalog, such as one whose session could not be
   * read. The same call already answered or under way keeps that answer.
   */
  async fail(call: ActionCall, error: unknown): Promise<Receipt> {
    return this.#receipts.get(call.idempotencyKey) ?? this.#inflight.get(call.idempotencyKey) ?? this.#fail(call, error);
  }

  #fail(call: ActionCall, error: unknown): Receipt {
    this.onError(error, call.key);
    return this.#answer(call, RECEIPT_STATUSES.failed, this.#failure(error));
  }

  async #execute(call: ActionCall, action: ActionDefinition | undefined, origin: CallOrigin | undefined, forwarded: boolean): Promise<Receipt> {
    if (action === undefined || !(action.isAvailable?.() ?? true)) {
      return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: action === undefined ? RECEIPT_REASONS.unknownAction : RECEIPT_REASONS.notAvailable });
    }
    return this.#refusal(call, action, origin) ?? this.#dispatch(call, action, origin, forwarded);
  }

  /**
   * The answer to a call the action refuses: arguments that do not fit, a person-only action called by
   * an agent, a missing or stale revision. Undefined when the call may go ahead. A person-only call is
   * remembered as running before the caller is checked.
   */
  #refusal(call: ActionCall, action: ActionDefinition, origin: CallOrigin | undefined): Receipt | undefined {
    // The person's own click comes from a screen that knows what the action takes.
    const problem = call.byPerson === true ? undefined : argumentProblem(action.descriptor.jsonSchema ?? action.descriptor.arguments, call.args);
    if (problem !== undefined) return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.invalidArguments, detail: problem });
    if (action.personOnly === true) {
      this.#remember(call, action, origin?.onBehalf ?? BY_PERSON, CALL_STATES.running);
      if (call.byPerson !== true) return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.notAvailable, detail: PERSON_ONLY_DETAIL });
    }
    if (action.requiresRevision === true && call.expectedRevision === undefined) {
      return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.invalidArguments, detail: "expectedRevision is required" });
    }
    if (this.#isStale(call)) return this.#answer(call, RECEIPT_STATUSES.stale, { reason: RECEIPT_REASONS.staleRevision });
    return undefined;
  }

  /** Runs a call the action accepts: the person's at once, an unattributed one unless the policy holds it, an agent's on its behalf. */
  async #dispatch(call: ActionCall, action: ActionDefinition, origin: CallOrigin | undefined, forwarded: boolean): Promise<Receipt> {
    if (call.byPerson === true) return this.#run(action, call);
    if (origin === undefined) {
      if (!needsApproval(action.descriptor, this.policy)) return this.#run(action, call, isWrite(action.descriptor.kind) ? ALLOWED_BY.setting : undefined);
      this.hold({ call, descriptor: action.descriptor, mode: APPROVAL_MODES.approve, origin: null, forwarded });
      return this.#answer(call, RECEIPT_STATUSES.awaitingApproval);
    }
    this.#remember(call, action, origin.onBehalf, CALL_STATES.queued);
    return isWrite(action.descriptor.kind) ? this.#inTurn(() => this.#delegated(action, call, origin)) : this.#delegated(action, call, origin);
  }

  /** Runs `work` once every agent's write before it has been answered. */
  async #inTurn(work: () => Promise<Receipt>): Promise<Receipt> {
    const before = this.#writes;
    let release: () => void = () => undefined;
    this.#writes = new Promise<void>((resolve) => {
      release = resolve;
    });
    try {
      await before;
      return await work();
    } finally {
      release();
    }
  }

  /** An agent's call, decided by the delegations at the moment it would run. */
  async #delegated(action: ActionDefinition, call: ActionCall, origin: CallOrigin): Promise<Receipt> {
    // Taken over while it waited its turn.
    const taken = this.#receipts.get(call.idempotencyKey);
    if (taken !== undefined) return taken;
    if (this.#isStale(call)) return this.#answer(call, RECEIPT_STATUSES.stale, { reason: RECEIPT_REASONS.staleRevision });
    let answer: AuthorityAnswer;
    try {
      answer = await this.#ask(action, call, origin);
    } catch (error) {
      return this.#fail(call, error);
    }
    this.#update(call.idempotencyKey, { authority: answer, onBehalf: { ...origin.onBehalf, delegation: answer.delegation } });
    if (answer.authority === AUTHORITY.refuse) return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.notAvailable, detail: answer.reason });
    if (answer.authority === AUTHORITY.draft) {
      this.hold({ call, descriptor: action.descriptor, mode: APPROVAL_MODES.draft, origin, forwarded: true });
      return this.#answer(call, RECEIPT_STATUSES.awaitingApproval, { detail: answer.reason });
    }
    if (answer.authority === AUTHORITY.ask && isWrite(action.descriptor.kind)) {
      this.hold({ call, descriptor: action.descriptor, mode: APPROVAL_MODES.approve, origin, forwarded: true });
      return this.#answer(call, RECEIPT_STATUSES.awaitingApproval, { detail: answer.reason });
    }
    return this.#run(action, call, isWrite(action.descriptor.kind) ? allowedBy(answer) : undefined);
  }

  #ask(action: ActionDefinition, call: ActionCall, origin: CallOrigin): Promise<AuthorityAnswer> {
    return this.#authority({
      representative: origin.onBehalf.representative,
      action: call.key,
      projectId: projectNamedBy(call, action.descriptor) ?? origin.projectId,
      sessionIds: conversationsNamedBy(call, action.descriptor),
      conversation: origin.onBehalf.agent?.sessionId ?? null,
    });
  }

  #isStale(call: ActionCall): boolean {
    return call.expectedRevision !== undefined && call.expectedRevision !== this.#revision;
  }

  /** Holds a call until the person answers it; one another page held, or this page before it was loaded again, is taken up here. */
  hold(waiting: PendingApproval): void {
    this.#pending.set(waiting.call.idempotencyKey, waiting);
  }

  /**
   * The person's answer to a held call. An approval puts an agent's call to the delegations again
   * first, so a revocation since it was held applies; a draft the person sends is their own act.
   */
  async decide(idempotencyKey: string, approved: boolean): Promise<Receipt> {
    const waiting = this.#pending.get(idempotencyKey);
    if (waiting === undefined) throw new Error(`no call ${idempotencyKey} is waiting for approval`);
    this.#pending.delete(idempotencyKey);
    if (!approved) return this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.declinedByPerson });
    const action = this.#actions.get(waiting.call.key);
    if (action === undefined) return this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.notAvailable });
    if (waiting.mode === APPROVAL_MODES.approve && waiting.origin !== null) {
      let answer: AuthorityAnswer;
      try {
        answer = await this.#ask(action, waiting.call, waiting.origin);
      } catch (error) {
        return this.#fail(waiting.call, error);
      }
      this.#update(idempotencyKey, { authority: answer, onBehalf: { ...waiting.origin.onBehalf, delegation: answer.delegation } });
      if (answer.authority === AUTHORITY.refuse) return this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.notAvailable, detail: answer.reason });
      // Something the person allowed since covers it: it runs under that.
      if (answer.authority === AUTHORITY.run) return this.#run(action, waiting.call, allowedBy(answer));
    }
    return this.#run(action, waiting.call, ALLOWED_BY.person);
  }

  /** What became of a call the person is asked about, once they answered or it ran. */
  settled(idempotencyKey: string): Promise<Receipt> {
    return new Promise((resolve) => {
      const look = (): void => {
        const receipt = this.#receipts.get(idempotencyKey);
        if (receipt === undefined || receipt.status === RECEIPT_STATUSES.awaitingApproval) return;
        stop();
        resolve(receipt);
      };
      const stop = this.subscribe(look);
      look();
    });
  }

  /** Who stood behind a call, as far as it is decided now. */
  behind(idempotencyKey: string): OnBehalf | undefined {
    return this.#records.get(idempotencyKey)?.onBehalf;
  }

  /**
   * The person takes a call over: one held is declined, one waiting its turn never runs, and one
   * running is stopped and answered at once. An action already finished keeps its receipt.
   */
  takeOver(idempotencyKey: string): Receipt | undefined {
    if (this.#pending.has(idempotencyKey)) {
      const waiting = this.#pending.get(idempotencyKey);
      this.#pending.delete(idempotencyKey);
      return waiting === undefined ? undefined : this.#answer(waiting.call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.declinedByPerson, detail: TAKEN_OVER_DETAIL });
    }
    const record = this.#records.get(idempotencyKey);
    if (record === undefined || record.state === CALL_STATES.answered) return this.#receipts.get(idempotencyKey);
    this.#running.get(idempotencyKey)?.abort(new Error(TAKEN_OVER_DETAIL));
    this.#running.delete(idempotencyKey);
    const call: ActionCall = { key: record.key, args: record.args, idempotencyKey };
    return this.#answer(call, RECEIPT_STATUSES.rejected, { reason: RECEIPT_REASONS.declinedByPerson, detail: TAKEN_OVER_DETAIL });
  }

  async #run(action: ActionDefinition, call: ActionCall, allowedBy?: AllowedBy): Promise<Receipt> {
    const controller = new AbortController();
    this.#running.set(call.idempotencyKey, controller);
    this.#update(call.idempotencyKey, { state: CALL_STATES.running });
    const stopped = new Promise<never>((_resolve, reject) => {
      controller.signal.addEventListener("abort", () => { reject(controller.signal.reason instanceof Error ? controller.signal.reason : new Error(TAKEN_OVER_DETAIL)); }, { once: true });
    });
    try {
      const before = this.#revision;
      // A call taken over is answered by the take-over, never by the action's own late outcome.
      const onBehalf = this.#records.get(call.idempotencyKey)?.onBehalf ?? BY_PERSON;
      const result: unknown = await Promise.race([action.run(call.args, controller.signal, onBehalf, call.byPerson === true), stopped]);
      // The screen catches up with the action before the receipt says where things are; an action
      // that changes nothing visible is answered when the time is up. The clock says when: a
      // browser slows the timers of a tab nobody sees, so a count of steps could take minutes.
      if (action.descriptor.kind !== ACTION_KINDS.read) {
        const until = performance.now() + SETTLE_MS;
        while (this.#revision === before && performance.now() < until) await pause(SETTLE_STEP_MS);
      }
      return this.#answer(call, RECEIPT_STATUSES.executed, { ...(result === undefined ? {} : { result }), ...(allowedBy === undefined ? {} : { allowedBy }) });
    } catch (error) {
      const taken = controller.signal.aborted ? this.#receipts.get(call.idempotencyKey) : undefined;
      if (taken !== undefined) return taken;
      return this.#fail(call, error);
    } finally {
      if (this.#running.get(call.idempotencyKey) === controller) this.#running.delete(call.idempotencyKey);
    }
  }

  #failure(error: unknown): Pick<Receipt, "code" | "said" | "words"> & { reason: ReceiptReason; detail: string } {
    return {
      reason: RECEIPT_REASONS.error,
      detail: error instanceof Error ? error.message : String(error),
      ...(error instanceof ApiError ? refusalOf(error) : {}),
    };
  }

  #remember(call: ActionCall, action: ActionDefinition, onBehalf: OnBehalf, state: CallState): void {
    this.#records.set(call.idempotencyKey, {
      idempotencyKey: call.idempotencyKey,
      key: call.key,
      kind: action.descriptor.kind,
      args: call.args,
      onBehalf,
      state,
      authority: null,
      receipt: null,
      at: new Date().toISOString(),
    });
    while (this.#records.size > REMEMBERED_CALLS) {
      const oldest = this.#records.keys().next().value;
      if (oldest === undefined) break;
      this.#records.delete(oldest);
    }
    this.#changedHistory();
  }

  #update(idempotencyKey: string, change: Partial<Pick<CallRecord, "state" | "authority" | "receipt" | "onBehalf">>): void {
    const record = this.#records.get(idempotencyKey);
    if (record === undefined) return;
    this.#records.set(idempotencyKey, { ...record, ...change });
    this.#changedHistory();
  }

  #changedHistory(): void {
    this.#history = [...this.#records.values()].reverse();
    this.#notify();
  }

  #answer(
    call: ActionCall,
    status: ReceiptStatus,
    extra: { reason?: ReceiptReason; detail?: string; code?: string; result?: unknown; allowedBy?: AllowedBy } = {},
  ): Receipt {
    const receipt: Receipt = { key: call.key, idempotencyKey: call.idempotencyKey, status, ...extra, state: this.state() };
    const record = this.#records.get(call.idempotencyKey);
    if (record !== undefined) {
      this.#records.set(call.idempotencyKey, { ...record, receipt, state: status === RECEIPT_STATUSES.awaitingApproval ? record.state : CALL_STATES.answered });
      this.#history = [...this.#records.values()].reverse();
    }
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
    this.#listeners.tell();
  }
}
