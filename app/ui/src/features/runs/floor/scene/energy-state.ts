import { type Availability, AVAILABILITY } from "@contracts/timeline";
import { SECOND_MS } from "@core/time";
import type { Box, Spot } from "./energy-route";

/** One limit of an allowance, such as five hours or a week, as it stood at its last reading. Times are in milliseconds since the epoch. */
export interface EnergyWindow {
  readonly id: string;
  readonly label: string;
  /** What is left, from 0 to 100; null when the provider does not say. */
  readonly remaining: number | null;
  /** What the reading before this one said; null when there was none. */
  readonly previous: number | null;
  readonly measuredAt: number;
  /** When the provider says the window starts over; null when it does not say. */
  readonly resetsAt: number | null;
  readonly availability: Availability;
  /** When the window was first recorded with this availability. */
  readonly availableSince: number;
  /** The reading is too old to be taken for what is left now. */
  readonly stale: boolean;
}

/** One allowance, whoever draws from it. */
export interface EnergyDispenser {
  readonly id: string;
  /** The provider's key, such as `claude`; any other key gets a colour of its own. */
  readonly provider: string;
  readonly label: string;
  /** A character or two that tell it apart from every other, shown on it and at each seat it feeds. */
  readonly mark: string;
  readonly windows: readonly EnergyWindow[];
}

/** An occupied seat and the allowance its agent draws from. */
export interface EnergyConnection {
  readonly seatId: string;
  /** Null, or an id no dispenser has, for an agent whose allowance is not known: its cup says so and no tube leads there. */
  readonly dispenserId: string | null;
  /** Where the seat stands on the floor. */
  readonly seat: Spot;
  readonly working: boolean;
  /** Since when the agent waits at a limit; null when it does not. */
  readonly waitsSince: number | null;
}

/** What the energy station draws. The same input always gives the same picture. */
export interface EnergyInput {
  /** The instant shown, in the shift's own time, how much of that time passes in one of the viewer's, and when a change that began at a moment has settled: a few seconds later when left out. */
  readonly clock: { readonly time: number; readonly pace: number; readonly settles?: (from: number) => number };
  /** In the order they stand; a new one goes last, so the others keep their places. */
  readonly dispensers: readonly EnergyDispenser[];
  readonly connections: readonly EnergyConnection[];
  readonly layout: {
    /** The left end of the row of dispensers, which faces the person. */
    readonly station: Spot;
    /** The floor the tubes may use. */
    readonly bounds: Box;
    /** The furniture the tubes go around. */
    readonly obstacles: readonly Box[];
  };
  readonly reducedMotion: boolean;
}

/** What one window of a dispenser shows. */
export interface GaugeState {
  readonly id: string;
  readonly label: string;
  /** How full the glass stands, from 0 to 1; null for no liquid and no level. */
  readonly level: number | null;
  /** The last measured figure, never one on the way to it. */
  readonly remaining: number | null;
  readonly availability: Availability;
  readonly stale: boolean;
  /** The time left to the announced reset, 0 once it has passed; null when none was announced. */
  readonly resetsIn: number | null;
}

export interface DispenserState {
  readonly id: string;
  readonly label: string;
  readonly mark: string;
  readonly accent: string;
  readonly gauges: readonly GaugeState[];
}

/** A seat whose agent draws on an allowance no record names. */
export interface UnreadState {
  readonly seatId: string;
  readonly seat: Spot;
}

export interface ConnectionState {
  readonly seatId: string;
  readonly dispenserId: string;
  readonly seat: Spot;
  readonly accent: string;
  readonly mark: string;
  readonly flowing: boolean;
  /** How far the flow has come within one pulse, from 0 to 1. */
  readonly phase: number;
  /** How full the cup stands, from 0 to 1. */
  readonly cup: number;
}

export interface EnergyState {
  readonly dispensers: readonly DispenserState[];
  readonly connections: readonly ConnectionState[];
  readonly unread: readonly UnreadState[];
}

/** A level moves within the time a moment runs on for the viewer. */
const SETTLES_MS = 6 * SECOND_MS;
const settlesOf = ({ settles }: EnergyInput["clock"], from: number): number => settles?.(from) ?? from + SETTLES_MS;
const PULSE_MS = 0.9 * SECOND_MS;
const FULL = 100;

const ACCENTS: ReadonlyMap<string, string> = new Map([
  ["claude", "#ee8434"],
  ["codex", "#2fa866"],
  ["cursor", "#3f86e0"],
  ["antigravity", "#8f63dc"],
]);
/** The hues the accents above leave free, each from and to. */
const FREE_HUES = [[48, 100], [172, 194], [288, 350]] as const;

const hashOf = (text: string): number => Array.from(text).reduce((hash, character) => Math.imul(hash ^ (character.codePointAt(0) ?? 0), 16777619) >>> 0, 2166136261);

/** A provider's colour; one not known in advance gets a hue from its key, the same every time. */
export const accentOf = (provider: string): string => {
  const known = ACCENTS.get(provider);
  if (known !== undefined) return known;
  let along = hashOf(provider) % FREE_HUES.reduce((sum, [from, to]) => sum + to - from, 0);
  for (const [from, to] of FREE_HUES) {
    if (along < to - from) return `hsl(${String(from + along)}, 62%, 46%)`;
    along -= to - from;
  }
  return `hsl(${String(FREE_HUES[0][0])}, 62%, 46%)`;
};

/** How far a move that takes from `from` to `to` has come, slow at both ends. */
const eased = (time: number, from: number, to: number): number => {
  if (time >= to) return 1;
  const share = Math.max(0, (time - from) / (to - from));
  return share * share * (3 - 2 * share);
};

const measured = (remaining: number | null): number | null => (remaining === null || !Number.isFinite(remaining) ? null : Math.min(FULL, Math.max(0, remaining)));

const gaugeOf = (window: EnergyWindow, { clock, reducedMotion }: EnergyInput): GaugeState => {
  const remaining = measured(window.remaining);
  // A level first measured now has nothing to move from, so it is simply there.
  const from = measured(window.previous) ?? remaining;
  const share = reducedMotion ? 1 : eased(clock.time, window.measuredAt, settlesOf(clock, window.measuredAt));
  return {
    id: window.id,
    label: window.label,
    level: remaining === null || from === null ? null : (from + (remaining - from) * share) / FULL,
    remaining,
    availability: window.availability,
    stale: window.stale,
    resetsIn: window.resetsAt === null ? null : Math.max(0, window.resetsAt - clock.time),
  };
};

/**
 * When the allowance was found usable again after `since`; null while it was not. Only readings
 * count: each window that says anything must have said so after the wait began. An announced reset
 * time that has passed is no reading.
 */
const refreshedAt = (windows: readonly EnergyWindow[], since: number): number | null => {
  const telling = windows.filter((window) => window.availability !== AVAILABILITY.unknown);
  if (telling.length === 0 || !telling.every((window) => window.availability === AVAILABILITY.available && window.measuredAt > since)) return null;
  return Math.max(...telling.map((window) => window.availableSince));
};

const cupOf = ({ waitsSince, working }: EnergyConnection, { windows }: EnergyDispenser, { clock, reducedMotion }: EnergyInput): number => {
  if (waitsSince === null) return !working && windows.some((window) => window.availability === AVAILABILITY.limited) ? 0 : 1;
  const refreshed = refreshedAt(windows, waitsSince);
  const share = reducedMotion ? 1 : eased(clock.time, refreshed ?? waitsSince, settlesOf(clock, refreshed ?? waitsSince));
  return refreshed === null ? 1 - share : share;
};

/** How far the flow has come within one pulse, the same in every tube. */
export const pulseAt = ({ clock: { time, pace }, reducedMotion }: Pick<EnergyInput, "clock" | "reducedMotion">): number => {
  const pulses = reducedMotion || pace <= 0 ? 0 : time / (PULSE_MS * pace);
  return pulses - Math.floor(pulses);
};

/** When everything that began by the instant shown has settled, so only the flow still moves. */
export const settledAt = ({ clock, dispensers, connections }: EnergyInput): number => {
  let last = -Infinity;
  const settle = (from: number | null): void => { if (from !== null && from <= clock.time) last = Math.max(last, settlesOf(clock, from)); };
  for (const { windows } of dispensers) {
    for (const { measuredAt, availableSince } of windows) {
      settle(measuredAt);
      settle(availableSince);
    }
  }
  for (const { waitsSince } of connections) settle(waitsSince);
  return last;
};

/** What the station shows at the instant of the input's clock, from the input alone. */
export const energyState = (input: EnergyInput): EnergyState => {
  const dispensers = new Map(input.dispensers.map((dispenser) => [dispenser.id, dispenser]));
  const seats = [...new Map(input.connections.map((connection) => [connection.seatId, connection])).values()].sort((left, right) => (left.seatId < right.seatId ? -1 : 1));
  const sourceOf = ({ dispenserId }: EnergyConnection): EnergyDispenser | undefined => (dispenserId === null ? undefined : dispensers.get(dispenserId));
  const phase = pulseAt(input);
  return {
    dispensers: [...dispensers.values()].map((dispenser) => ({
      id: dispenser.id,
      label: dispenser.label,
      mark: dispenser.mark,
      accent: accentOf(dispenser.provider),
      gauges: dispenser.windows.map((window) => gaugeOf(window, input)),
    })),
    connections: seats.flatMap((connection) => {
      const dispenser = sourceOf(connection);
      if (dispenser === undefined) return [];
      const flowing = connection.working && connection.waitsSince === null;
      return [{
        seatId: connection.seatId,
        dispenserId: dispenser.id,
        seat: connection.seat,
        accent: accentOf(dispenser.provider),
        mark: dispenser.mark,
        flowing,
        phase: flowing ? phase : 0,
        cup: cupOf(connection, dispenser, input),
      }];
    }),
    unread: seats.filter((connection) => sourceOf(connection) === undefined).map(({ seatId, seat }) => ({ seatId, seat })),
  };
};
