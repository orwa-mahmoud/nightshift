import { useSeatAsked } from "../agents/use-seat-asked";
import type { Placed } from "./role-arguments";

/** Places the seats of one call, and keeps what to tell it of a model that its agent does not list. */
export const usePlacing = () => {
  const seatAsked = useSeatAsked("shift");
  const placing = () => {
    const notes: (string | null)[] = [];
    const placed: Placed = (named) => {
      const { seat, note } = seatAsked(named);
      notes.push(note);
      return seat;
    };
    return { placed, notes };
  };
  return { placing, seatAsked };
};
