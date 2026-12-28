import type { Freed, StorageGives, StoragePiece } from "@contracts/health";

export const NOTHING_FREED: Freed = { least: 0, most: 0 };

/** What several removals give back together. */
export const sumFreed = (all: readonly Freed[]): Freed => all.reduce((sum, { least, most }) => ({ least: sum.least + least, most: sum.most + most }), NOTHING_FREED);

/** What comes back when the pieces that `goes` picks are removed together. */
export const givenBack = (gives: readonly StorageGives[], goes: (piece: StoragePiece) => boolean): Freed => sumFreed(gives.filter(({ pieces }) => pieces.every(goes)).map(({ freed }) => freed));

/** What removing every one of `all` gives back. */
export const freedBy = (all: readonly Readonly<{ freed: Freed }>[]): Freed => sumFreed(all.map(({ freed }) => freed));
