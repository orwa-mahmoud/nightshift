import type { TokenCount } from "@contracts/shifts";

/** The tokens a receipt recorded, as one count; none when usage was not recorded. */
export const tokensOf = (tokens: TokenCount | undefined): number | undefined =>
  tokens === undefined ? undefined : tokens.input + tokens.cacheWrite + tokens.cacheRead + tokens.output + tokens.reasoning;
