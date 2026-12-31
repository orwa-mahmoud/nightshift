/** The actions that change what stands above the items of a list, as a click and a conversation name them. */
export interface ListActions {
  readonly gates: string;
  readonly section: string;
  readonly opening: string;
  readonly moveSection: string;
  readonly removeSection: string;
  readonly team: string;
  readonly roles: string;
  /** Who builds, reviews and takes over one item; null where only the lines for every item change. */
  readonly itemRoles: string | null;
  readonly agent: string;
  readonly atOnce: string;
  readonly commits: string;
}

/** A list that changes on screen: a waiting plan's, or that of a shift. */
export interface EditedList {
  /** What names it in the arguments of its actions. */
  readonly on: Readonly<Record<string, string>>;
  readonly actions: ListActions;
}
