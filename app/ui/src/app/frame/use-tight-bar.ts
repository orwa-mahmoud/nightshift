import { NAME_AWAY } from "@shared/ui/tight-bar";
import { useLayoutEffect, useState } from "react";

/** The room to spare before the names come back, so a bar at the very edge never flickers between the two. */
const SPARE_PX = 8;

const widthOf = (element: Element): number => element.getBoundingClientRect().width;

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
      const needed = [...tools.querySelectorAll(`[${NAME_AWAY}]`)].reduce((sum, name) => sum + widthOf(name), tools.scrollWidth);
      setTight((before) => needed > room + (before ? -SPARE_PX : 1));
    };
    measure();
    const observer = new ResizeObserver(measure);
    for (const one of [column, ...tools.children]) observer.observe(one);
    return () => { observer.disconnect(); };
  }, [tools]);
  return tight;
};
