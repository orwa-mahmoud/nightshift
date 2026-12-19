import { useWindowEvent } from "@mantine/hooks";
import { useRef } from "react";

const DIALOG = '[role="dialog"]';

/**
 * Escape for a dialog that opens others above it, such as a confirmation: each press closes the one it
 * was pressed in and leaves this one open behind it. Spread the result on the `Modal`. A list open
 * inside the dialog marks its field and closes first, as it does in any `Modal`.
 */
export const useOwnEscape = (opened: boolean, onClose: () => void) => {
  const root = useRef<HTMLDivElement>(null);
  useWindowEvent(
    "keydown",
    (event) => {
      if (!opened || event.key !== "Escape" || event.isComposing) return;
      const target = event.target instanceof Element ? event.target : null;
      if (target?.getAttribute("data-mantine-stop-propagation") === "true") return;
      const pressedIn = target?.closest(DIALOG) ?? null;
      if (pressedIn === null || pressedIn === root.current?.querySelector(DIALOG)) onClose();
    },
    { capture: true },
  );
  return { ref: root, closeOnEscape: false };
};
