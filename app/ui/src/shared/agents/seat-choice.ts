import { type Seat as StartSeat, seatOf, seatText } from "@contracts/agents";
import type { Seat } from "@contracts/plans";
import { textArgument } from "../catalog/arguments";
import { seatFrom } from "./seat-from";

/** A model picker's value as the seat a plan starts on; an empty host when the value names none. */
export const startSeatOfChoice = (value: string): StartSeat => seatOf(value) ?? { host: "" };

/** A model picker's value (`host` or `host/connection`, then `model <id>`) as a seat a plan records, and back. */
export const seatOfChoice = (value: string): Seat => startSeatOfChoice(value);

type SeatWords = { readonly [part in keyof StartSeat]?: string | undefined };

/** Whether two seats name the same agent, connection, model and effort. */
export const sameSeat = (left: SeatWords | null, right: SeatWords | null): boolean =>
  left?.host === right?.host && left?.connection === right?.connection && left?.model === right?.model && left?.effort === right?.effort;

/** The seat at another effort; null leaves it to the model. */
export const atEffort = ({ host, connection, model }: Seat, effort: string | null): Seat => seatFrom({ host, connection: connection ?? null, model: model ?? null, effort });

/** A seat with the effort a call gives beside it. */
export const withEffort = <T extends Seat>(seat: T, effort: unknown): T => (textArgument(effort) === "" ? seat : { ...seat, effort: textArgument(effort) });

export const choiceOfSeat = (seat: SeatWords | null | undefined): string | null => {
  if (seat?.host === undefined || seat.host === "") return null;
  return seatText({ host: seat.host, ...(seat.connection === undefined ? {} : { connection: seat.connection }), ...(seat.model === undefined ? {} : { model: seat.model }) });
};
