import type { ActionCall, ActionDescriptor, Receipt } from "../../../contracts/catalog.js";
import { EVENT_TYPES } from "../../../contracts/events.js";
import type { EventHub } from "../event-hub.js";

/** How long a forwarded call waits for the screen's receipt. A held write answers at once as awaiting approval. */
export const CATALOG_CALL_TIMEOUT_MS = 30_000;

export class NoScreenError extends Error {
  constructor() {
    super("no screen of the app is open to run this action; open the app in the browser and try again");
    this.name = "NoScreenError";
  }
}

/**
 * The catalog lives in the open screen. Agents reach it through the server: the screen reports what
 * it offers, the server forwards each call over the live stream, and the screen posts the receipt back.
 */
export class CatalogBridge {
  readonly #events: EventHub;
  readonly #waiting = new Map<string, { resolve: (receipt: Receipt) => void; timer: NodeJS.Timeout }>();
  #descriptors: readonly ActionDescriptor[] = [];
  #screenId: string | undefined;
  #counter = 0;

  constructor(events: EventHub) {
    this.#events = events;
  }

  /** The screen that reported last runs the calls agents make. */
  report(screenId: string, descriptors: readonly ActionDescriptor[]): void {
    this.#screenId = screenId;
    this.#descriptors = descriptors;
  }

  descriptors(): readonly ActionDescriptor[] {
    return this.#events.size === 0 ? [] : this.#descriptors;
  }

  /** A screen has reported its catalog and is still connected, so a call can be forwarded to it. */
  hasScreen(): boolean {
    return this.#screenId !== undefined && this.#events.size > 0;
  }

  call(call: ActionCall, by?: { readonly sessionId: string; readonly title: string }): Promise<Receipt> {
    const screenId = this.#screenId;
    if (this.#events.size === 0 || screenId === undefined) return Promise.reject(new NoScreenError());
    this.#counter += 1;
    const callId = `call-${String(Date.now())}-${String(this.#counter)}`;
    return new Promise<Receipt>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#waiting.delete(callId);
        reject(new Error(`the screen did not answer the call ${call.key} within ${String(CATALOG_CALL_TIMEOUT_MS / 1000)} seconds`));
      }, CATALOG_CALL_TIMEOUT_MS);
      this.#waiting.set(callId, { resolve, timer });
      this.#events.publish({ type: EVENT_TYPES.catalogCall, callId, screenId, call, ...(by === undefined ? {} : { by }), at: new Date().toISOString() });
    });
  }

  /** The screen's receipt for a forwarded call. Unknown ids are refused by name. */
  resolve(callId: string, receipt: Receipt): void {
    const waiting = this.#waiting.get(callId);
    if (waiting === undefined) throw new Error(`no forwarded call ${callId} is waiting for a receipt`);
    clearTimeout(waiting.timer);
    this.#waiting.delete(callId);
    waiting.resolve(receipt);
  }
}
