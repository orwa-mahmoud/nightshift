import type { Seat } from "@contracts/agents";
import { MODEL_ROLES, type ModelRole } from "@contracts/settings";
import type { SeatParts } from "@shared/agents/use-seat-offer";
import { textIn } from "./field";

/** A seat as a rules file writes it. */
type Written = Readonly<Partial<Record<keyof Seat, unknown>>>;

const isWritten = (value: unknown): value is Written => typeof value === "object" && value !== null;

/** The parts of the seat a setting holds; empty ones for a seat nobody named. */
export const partsIn = (value: unknown): SeatParts => {
  const written: Written = isWritten(value) ? value : {};
  const { host, connection, model, effort } = written;
  const agent = [textIn(host), textIn(connection)].filter((part) => part !== "").join("/");
  return { host: agent, model: textIn(model), effort: textIn(effort) };
};

/** The parts of every seat a setting's list holds. */
export const seatsIn = (value: unknown): readonly SeatParts[] => (Array.isArray(value) ? value.map(partsIn) : []);

/** The role a setting names a seat for: `agents.builder` and what follows it are about the Builder. */
export const roleOf = (setting: string): ModelRole | undefined => Object.values(MODEL_ROLES).find((role) => role === setting.split(".")[1]);
