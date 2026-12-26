import type { CleanCandidate } from "@contracts/health";

/** The bytes a set of leftovers holds. */
export const bytesOf = (files: readonly Pick<CleanCandidate, "bytes">[]): number => files.reduce((sum, file) => sum + file.bytes, 0);
