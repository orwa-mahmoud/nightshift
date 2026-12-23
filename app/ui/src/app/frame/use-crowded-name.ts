import { useLayoutEffect, useState } from "react";

/** The room to spare before the button's words come back, so a bar at the very edge never flickers between the two. */
const SPARE_PX = 16;

/** How wide the page's name, the pages above it and its state are together. */
const usedBy = (row: Element): number => {
  const boxes = [...row.children].map((one) => one.getBoundingClientRect()).filter((box) => box.width > 0);
  return boxes.length === 0 ? 0 : Math.max(...boxes.map((box) => box.right)) - Math.min(...boxes.map((box) => box.left));
};

/** Whether a name does not fit on one line: cut at its end, or on a second line on a phone. */
const isLong = (name: Element): boolean => name.scrollWidth > name.clientWidth + 1 || name.clientHeight > 1.5 * Number.parseFloat(getComputedStyle(name).lineHeight);

/**
 * Whether the page's name would be cut short by the words of the button beside it. The button then keeps
 * its icon alone, and its words are still read aloud; they come back once both fit.
 */
export const useCrowdedName = (title: HTMLElement | null, primary: HTMLElement | null): boolean => {
  const [crowded, setCrowded] = useState(false);
  useLayoutEffect(() => {
    if (title === null || primary === null) return undefined;
    const measure = () => {
      const row = title.firstElementChild;
      const name = title.querySelector("h1");
      const words = primary.querySelector(".mantine-Button-label");
      if (row === null || name === null || words === null) {
        setCrowded(false);
        return;
      }
      setCrowded((before) => (before ? title.clientWidth - usedBy(row) < words.scrollWidth + SPARE_PX : isLong(name)));
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(title);
    sizes.observe(primary);
    const words = new MutationObserver(measure);
    for (const place of [title, primary]) words.observe(place, { childList: true, characterData: true, subtree: true });
    return () => {
      sizes.disconnect();
      words.disconnect();
    };
  }, [title, primary]);
  return crowded;
};
