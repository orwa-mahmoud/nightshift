import { ITEM_STATES, type ItemState } from "../../contracts/punch-list.js";

const ITEMS_HEADING = /^##[ \t]*Items[ \t]*\r?$/m;
const ITEM_LINE = /^- \[([ xX-])\][ \t]*(.*)$/;
const ITEM_ID = /<!--[ \t]*id:[ \t]*([a-z0-9]+)[ \t]*-->[ \t]*$/;

interface PunchItemLine {
  readonly id: string | undefined;
  readonly title: string;
  readonly state: ItemState;
}

const itemState = (mark: string): ItemState => {
  if (mark === "x" || mark === "X") return ITEM_STATES.ticked;
  if (mark === "-") return ITEM_STATES.stopped;
  return ITEM_STATES.open;
};

/** The contract and the lines belonging to the Items section, when the list has one. */
export const splitPunchList = (markdown: string): { contract: string; itemLines: string[] | null } => {
  const heading = ITEMS_HEADING.exec(markdown);
  if (heading === null) return { contract: markdown, itemLines: null };
  const lines = markdown.slice(heading.index + heading[0].length).split(/\r?\n/);
  const nextSection = lines.findIndex((line) => line.startsWith("## "));
  return { contract: markdown.slice(0, heading.index), itemLines: nextSection === -1 ? lines : lines.slice(0, nextSection) };
};

/** An item's top-level checkbox, with its trailing ID comment kept apart from the title. */
export const readPunchItem = (line: string): PunchItemLine | undefined => {
  const box = ITEM_LINE.exec(line);
  const mark = box?.[1];
  const body = box?.[2];
  if (mark === undefined || body === undefined) return undefined;
  const id = ITEM_ID.exec(body);
  const rawTitle = (id === null ? body : body.slice(0, id.index)).trim();
  const title = /^\*\*(.*)\*\*$/.exec(rawTitle)?.[1]?.trim() ?? rawTitle;
  return { id: id?.[1], title, state: itemState(mark) };
};
