import { NAME_AWAY } from "@shared/ui/tight-bar";
import { useLayoutEffect, useState } from "react";

/** The room to spare before the names come back, so a bar at the very edge never flickers between the two. */
const SPARE_PX = 8;

/** What a round button takes: a closed search, the menu of actions, or the button that adds as its plus alone. */
const ROUND_PX = 36;

/** What a list's sorting, filters and layouts take together on the page that has them all. */
const LIST_TOOLS_PX = 158;

/** How the bar fits: whether the views' names are put away, and whether the button that adds is its icon alone. */
export interface BarFit {
  readonly tight: boolean;
  readonly short: boolean;
}

const ROOMY: BarFit = { tight: false, short: false };

const widthOf = (element: Element | null | undefined): number => element?.getBoundingClientRect().width ?? 0;
const pixels = (value: string): number => Number.parseFloat(value) || 0;

/** The empty edge a box keeps around what it holds, both sides together. */
const edgesOf = (element: Element): number => {
  const style = getComputedStyle(element);
  return pixels(style.paddingInlineStart) + pixels(style.paddingInlineEnd) + pixels(style.borderInlineStartWidth) + pixels(style.borderInlineEndWidth);
};

/** What the button's words bring with them: the space after its icon, and the wider ends. */
const AROUND_WORDS_PX = 18;

/** How much wider the button that adds is with its words than as its icon alone, whichever of the two shows. */
const wordsOf = (primary: Element | null | undefined): number => {
  const words = primary?.querySelector(".mantine-Button-label");
  return words ? words.scrollWidth + AROUND_WORDS_PX : 0;
};

/** The bar's places, as the frame draws them. */
export interface BarPlaces {
  /** The row of the sections, the list's tools and the search. */
  readonly row: HTMLElement | null;
  readonly sections: HTMLElement | null;
  readonly tools: HTMLElement | null;
  readonly title: HTMLElement | null;
  readonly primary: HTMLElement | null;
}

/**
 * How the bar's places fit the page's column. The views keep one look on every one of them: the room is
 * reckoned for the view with the most tools, with the search closed and the button that adds as its icon,
 * whatever the open view has. The button gets its words only where the names leave room for them.
 */
export const useTightBar = ({ row, sections, tools, title, primary }: BarPlaces): BarFit => {
  const [fit, setFit] = useState(ROOMY);
  useLayoutEffect(() => {
    const bar = row?.parentElement;
    const column = bar?.parentElement;
    if (!row || !sections || !tools || !title || !bar || !column) return undefined;
    const measure = () => {
      const gap = pixels(getComputedStyle(row).columnGap);
      const apart = pixels(getComputedStyle(column).columnGap);
      const beside = [...column.children].filter((one) => one !== bar).reduce((sum, one) => sum + apart + widthOf(one), 0);
      const room = column.clientWidth - edgesOf(column) - beside;
      const names = [...sections.querySelectorAll(`[${NAME_AWAY}]`)].reduce((sum, name) => sum + widthOf(name), 0);
      const views = (sections.firstElementChild?.scrollWidth ?? 0) + names;
      const inRow = edgesOf(row) + views + gap + Math.max(widthOf(tools), LIST_TOOLS_PX) + gap + ROUND_PX;
      // On a phone the row has a line of the bar to itself; elsewhere it shares the line with the name and the actions.
      const ownLine = getComputedStyle(bar).display === "grid";
      const icon = widthOf(title.previousElementSibling);
      const shared = ownLine ? 0 : icon + gap + widthOf(title) + gap + gap + ROUND_PX + gap + ROUND_PX;
      const needed = edgesOf(bar) + shared + inRow;
      setFit((before) => {
        const tight = views > 0 && needed > room + (before.tight ? -SPARE_PX : 1);
        const short = views > 0 && !tight && !ownLine && needed + wordsOf(primary?.firstElementChild) > room + (before.short ? -SPARE_PX : 1);
        return before.tight === tight && before.short === short ? before : { tight, short };
      });
    };
    measure();
    const observer = new ResizeObserver(measure);
    for (const one of [column, ...column.children, ...bar.children, ...row.children, primary]) if (one) observer.observe(one);
    return () => { observer.disconnect(); };
  }, [row, sections, tools, title, primary]);
  return fit;
};
