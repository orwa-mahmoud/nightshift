/** A local date-and-time field's value as an ISO time; empty is null. */
export const isoTimeOf = (local: string): string | null => {
  if (local === "") return null;
  const at = new Date(local);
  if (Number.isNaN(at.getTime())) throw new Error(`${local} is not a date and time`);
  return at.toISOString();
};
