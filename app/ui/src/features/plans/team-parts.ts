/** The parts of a plan's team a person goes to from above its items. */
export const TEAM_PARTS = { coordinator: "coordinator", builders: "builders", review: "review" } as const;
export type TeamPart = (typeof TEAM_PARTS)[keyof typeof TEAM_PARTS];

/** A part that was asked for, with a number that grows with each ask. */
export interface TeamAsk {
  readonly part: TeamPart;
  readonly ask: number;
}
