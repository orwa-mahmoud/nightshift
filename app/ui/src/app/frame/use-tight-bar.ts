import { NAME_AWAY } from "@shared/ui/tight-bar";
import { useLayoutEffect, useState } from "react";

/** The room to spare before the names come back, so a bar at the very edge never flickers between the two. */
const SPARE_PX = 8;

const widthOf = (element: Element): number => element.getBoundingClientRect().width;

/** The room a place of the row needs: all it holds, also what it scrolls away, or the least width of one that can be squeezed. */
const needs = (place: Element): number => {
  const { minWidth, overflowX } = getComputedStyle(place);
  const least = Number.parseFloat(minWidth);
  return overflowX === "visible" && least > 0 ? Math.min(widthOf(place), least) : Math.max(widthOf(place), place.scrollWidth);
};

/**
 * Whether the bar's tools, with every view's name written out, need more room than the page's column
 * leaves them. The names put away are reckoned in, so the answer is the same either way.
 */
export const useTightBar = (tools: HTMLElement | null): boolean => {
  const [tight, setTight] = useState(false);
  useLayoutEffect(() => {
    const bar = tools?.parentElement;
    const column = bar?.parentElement;
    if (tools === null || !bar || !column) return undefined;
    const measure = () => {
      const { paddingInlineStart, paddingInlineEnd } = getComputedStyle(column);
      const beside = [...column.children].filter((one) => one !== bar).reduce((sum, one) => sum + widthOf(one), widthOf(bar) - widthOf(tools));
      const room = column.clientWidth - Number.parseFloat(paddingInlineStart) - Number.parseFloat(paddingInlineEnd) - beside;
      const held = [...tools.children].reduce((sum, place) => sum + needs(place) - widthOf(place), tools.scrollWidth);
      const needed = [...tools.querySelectorAll(`[${NAME_AWAY}]`)].reduce((sum, name) => sum + widthOf(name), held);
      setTight((before) => needed > room + (before ? -SPARE_PX : 1));
    };
    measure();
    const observer = new ResizeObserver(measure);
    for (const one of [column, ...bar.children, ...tools.children]) observer.observe(one);
    return () => { observer.disconnect(); };
  }, [tools]);
  return tight;
};
