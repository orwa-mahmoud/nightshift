import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

/** Opens a line of an item's card by its name, such as Builder or Reviewers. */
export const openLine = async (card: HTMLElement, name: string): Promise<void> => {
  await userEvent.click(within(card).getByRole("button", { name: new RegExp(`^Change: ${name}, `) }));
};

/** The line of an item's card that holds a place, such as Judge 2. */
const LINES = [["Builder of", "Several compete"], ["Judge", "Several compete"], ["Builder", "Builder"], ["Reviewer", "Reviewers"], ["Stand-in", "Stand-ins"]] as const;

/** Opens the fields of one agent of an item: its line first, then its own, which a line of one agent opens with. */
export const openAgent = async (card: HTMLElement, name: string): Promise<HTMLElement> => {
  const line = LINES.find(([start]) => name.startsWith(start));
  if (line === undefined) throw new Error(`no line of an item holds ${name}`);
  await openLine(card, line[1]);
  const row = within(card).getByRole("group", { name });
  const change = within(row).queryByRole("button", { name: `Change: ${name}` });
  if (change !== null && change.getAttribute("aria-expanded") !== "true") await userEvent.click(change);
  return row;
};

/** Opens a line that holds for every item, or the button that adds it, and answers the part above the items. */
export const openEvery = async (name: string): Promise<HTMLElement> => {
  const every = (await screen.findByRole("heading", { name: "For every item" })).closest("section");
  if (every === null) throw new Error("no part for every item");
  await userEvent.click(within(every).getByRole("button", { name: new RegExp(`^(Change:|Add) ${name}\\b`) }));
  return every;
};
