import { isRecord } from "@shared/catalog/arguments";

/** A project that is off the list now. */
export interface Removed {
  readonly name: string;
  /** The folder of its Nightshift files, when they were deleted with it. */
  readonly deleted: string | null;
}

/** What a page that removed its project hands to the list it leads back to, as the state of that address. */
export const handedOver = (removed: Removed): { readonly removed: Removed } => ({ removed });

/** What another page handed to the list; null when the person came there by themselves. */
export const removedOf = (state: unknown): Removed | null => (isRecord(state) && isRecord(state.removed) ? (state as { readonly removed: Removed }).removed : null);
