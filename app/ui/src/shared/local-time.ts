/** A local date-and-time field's value as an ISO time; empty is null. */
export const isoTimeOf = (local: string): string | null => {
  if (local === "") return null;
  const at = new Date(local);
  if (Number.isNaN(at.getTime())) throw new Error(`${local} is not a date and time`);
  return at.toISOString();
};

/** Whether a local date-and-time field holds a time `now` has reached already; an empty one holds none. */
export const isPast = (local: string, now: Date): boolean => local !== "" && new Date(local).getTime() <= now.getTime();

/** Whether a local date-and-time field holds a time after `now`; an empty one holds none. */
export const isAhead = (local: string, now: Date): boolean => local !== "" && new Date(local).getTime() > now.getTime();
