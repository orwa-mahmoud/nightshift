import type { Seat } from "@contracts/agents";

/** A seat as the records keep it: a part nobody chose is null. */
interface KeptSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/** A kept seat with only the parts that were chosen. */
export const seatFrom = ({ host, connection, model, effort }: KeptSeat): Seat => ({
  host,
  ...(connection === null ? {} : { connection }),
  ...(model === null ? {} : { model }),
  ...(effort === null ? {} : { effort }),
});
