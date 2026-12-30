import type { TokenCount } from "@contracts/shifts";

/** All the tokens recorded, as one count; none when usage was not recorded. Reasoning is part of the output, so it is not added again. */
export const tokensOf = (tokens: TokenCount | undefined): number | undefined => {
  if (tokens === undefined) return undefined;
  const all = tokens.input + tokens.cacheWrite + tokens.cacheRead + tokens.output;
  return all === 0 ? undefined : all;
};
