import { useCallback, useState } from "react";

/** The widths a table was last measured at, in pixels: the room it was given, and the least it can be drawn in, null until it was once too wide. */
interface Measured {
  readonly room: number;
  readonly needed: number | null;
}

/** How far a table reaches past the box it scrolls in, null while no table is drawn. */
const overflowOf = (box: HTMLElement): number | null => {
  const table = box.querySelector("table");
  if (table === null) return null;
  let most = 0;
  for (let around = table.parentElement; around !== null && around !== box.parentElement; around = around.parentElement) most = Math.max(most, around.scrollWidth - around.clientWidth);
  return most;
};

/**
 * Whether the room a list has is too narrow for its table, so that it would be scrolled sideways.
 * A table that did not fit is drawn again once the list has the room it needed.
 */
export const useTableRoom = (): { readonly watch: (box: HTMLElement | null) => (() => void) | undefined; readonly tooNarrow: boolean } => {
  const [{ room, needed }, setMeasured] = useState<Measured>({ room: 0, needed: null });
  const watch = useCallback((box: HTMLElement | null) => {
    if (box === null) return undefined;
    const measure = () => {
      const width = box.clientWidth;
      const overflow = overflowOf(box);
      setMeasured((last) => {
        const least = overflow !== null && overflow > 1 ? width + overflow : last.needed;
        return last.room === width && last.needed === least ? last : { room: width, needed: least };
      });
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(box);
    // The rows come and change after the list is drawn, and a table they widen keeps the size of its box.
    const drawn = new MutationObserver(measure);
    drawn.observe(box, { childList: true, subtree: true });
    return () => { sizes.disconnect(); drawn.disconnect(); };
  }, []);
  return { watch, tooNarrow: needed !== null && room < needed };
};
