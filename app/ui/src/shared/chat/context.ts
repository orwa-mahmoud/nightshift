import type { ChangeSessionRequest, ContextPart, KeptEvent, SessionPurpose } from "@contracts/chat";
import { SESSION_PURPOSES } from "@contracts/chat";
import { modelWindowOf } from "@contracts/model-windows";
import type { ContextThresholds } from "@contracts/settings";

/** What is known about the room a conversation takes, from every report its host gave so far. */
export interface ContextState {
  /** Tokens the conversation holds in the window now; null when the host has not said since it last changed. */
  readonly used: number | null;
  /** The window the host reported for the model in use. */
  readonly hostWindow: number | null;
  /** The model the host says answered. */
  readonly model: string | null;
  readonly parts: Readonly<Partial<Record<ContextPart, number>>>;
}

export const NO_CONTEXT: ContextState = { used: null, hostWindow: null, model: null, parts: {} };

/**
 * The room a conversation takes, from its events in order. Each report is laid over the one
 * before. What a change makes stale is forgotten, never carried: a compaction leaves the room in
 * use unknown until the host reports again, another model leaves the window unknown, and another
 * agent or connection starts from nothing.
 */
export const contextOf = (events: readonly KeptEvent[]): ContextState => {
  let state = NO_CONTEXT;
  for (const { event } of events) {
    if (event.kind === "context") {
      state = { used: event.used ?? state.used, hostWindow: event.window ?? state.hostWindow, model: event.model ?? state.model, parts: { ...state.parts, ...event.parts } };
    } else if (event.kind === "compaction") {
      state = { ...state, used: null, parts: {} };
    } else if (event.kind === "switch") {
      if (event.what === "host" || event.what === "connection") state = NO_CONTEXT;
      else if (event.what === "model") state = { ...state, hostWindow: null, model: null };
    }
  }
  return state;
};

/** Where a window's size comes from: the person's own figure for the model, the host's report, or the shipped table. */
export const WINDOW_SOURCES = { person: "person", host: "host", table: "table" } as const;
export type WindowSource = (typeof WINDOW_SOURCES)[keyof typeof WINDOW_SOURCES];

export interface WindowOf {
  readonly tokens: number;
  readonly source: WindowSource;
}

/**
 * The window that applies: the person's own figure for the model, then what the host reported,
 * then the shipped table's row for the model. Null when none of them names one.
 */
export const windowFor = (own: number | null, hostWindow: number | null, model: string | null): WindowOf | null => {
  if (own !== null && own > 0) return { tokens: own, source: WINDOW_SOURCES.person };
  if (hostWindow !== null && hostWindow > 0) return { tokens: hostWindow, source: WINDOW_SOURCES.host };
  const row = model === null ? "unknown" : modelWindowOf(model);
  return row === "unknown" ? null : { tokens: row.tokens, source: WINDOW_SOURCES.table };
};

/** The share of the window in use, from 0; over 1 when the conversation holds more than the window. Null when either is unknown. */
export const shareOf = (used: number | null, window: WindowOf | null): number | null => (used === null || window === null ? null : used / window.tokens);

/** How the ring is drawn: neutral with no share to show, then calm, amber and red by the person's thresholds. */
export const RING_TONES = { neutral: "neutral", calm: "calm", amber: "amber", red: "red" } as const;
export type RingTone = (typeof RING_TONES)[keyof typeof RING_TONES];

export const toneOf = (share: number | null, thresholds: ContextThresholds): RingTone => {
  if (share === null) return RING_TONES.neutral;
  const percent = share * 100;
  if (percent >= thresholds.red) return RING_TONES.red;
  return percent >= thresholds.amber ? RING_TONES.amber : RING_TONES.calm;
};

const trimmed = (value: number): string => String(Number(value.toFixed(2)));

/** A token count as the ring's centre writes it: `200k`, `1M`, `1.05M`. */
export const sizeLabel = (tokens: number): string => {
  if (tokens >= 1_000_000) return `${trimmed(tokens / 1_000_000)}M`;
  if (tokens >= 1_000) return `${trimmed(tokens / 1_000)}k`;
  return String(tokens);
};

/** What a change of agent, connection or model does to the conversation's room at its destination. */
export type SwitchCheck =
  /** The destination starts a fresh session from the shift's files; the conversation so far is not sent to it. */
  | { readonly kind: "fresh" }
  /** What is carried over is more than the destination's window holds. */
  | { readonly kind: "over"; readonly carried: number; readonly window: number }
  | { readonly kind: "fits" };

interface SwitchInput {
  readonly purpose: SessionPurpose;
  readonly change: ChangeSessionRequest;
  /** Tokens the conversation holds now, when the host has said. */
  readonly used: number | null;
  /** The destination model's window, when one is known. */
  readonly destinationWindow: WindowOf | null;
}

/**
 * The check before a switch, on what is carried to the destination only. A shift's session that
 * moves to another agent or connection carries nothing of the conversation, so there is nothing
 * to weigh. Anything else carries the conversation: it is weighed against the destination's
 * window when both are known, and never against a guess.
 */
export const switchCheck = ({ purpose, change, used, destinationWindow }: SwitchInput): SwitchCheck => {
  const moves = change.host !== undefined || change.connection !== undefined;
  if (purpose === SESSION_PURPOSES.shift && moves) return { kind: "fresh" };
  if (used !== null && destinationWindow !== null && used > destinationWindow.tokens) return { kind: "over", carried: used, window: destinationWindow.tokens };
  return { kind: "fits" };
};
