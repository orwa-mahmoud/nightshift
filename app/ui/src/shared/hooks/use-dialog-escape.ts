import { getDefaultZIndex } from "@mantine/core";
import { useEffect, useEffectEvent } from "react";
import { isComposing } from "./composing";

interface OpenDialog {
  readonly level: number;
  readonly close: () => void;
}

/** The dialogs open now, in the order they opened. */
const dialogs: OpenDialog[] = [];

/** The dialog in front: the one on the highest level, the last opened of those that share it. */
const inFront = (): OpenDialog | undefined => dialogs.toSorted((left, right) => left.level - right.level).at(-1);

/** One listener for every dialog, so one press is answered once whatever closes because of it. */
const onKeyDown = (event: KeyboardEvent): void => {
  if (event.key !== "Escape" || isComposing(event)) return;
  // A list open inside the dialog marks its field and closes first.
  if ((event.target instanceof HTMLElement || event.target instanceof SVGElement) && event.target.dataset.mantineStopPropagation === "true") return;
  inFront()?.close();
};

export const DIALOG_LEVEL = getDefaultZIndex("modal");

/**
 * Escape for a dialog: each press closes only the one in front, so a question or an agent's request
 * leaves the dialog behind it open with what was typed there. Spread the result on the `Modal`, whose
 * own handling closes every dialog at once.
 */
export const useDialogEscape = (opened: boolean, onClose: () => void, level: number = DIALOG_LEVEL) => {
  const close = useEffectEvent(onClose);
  useEffect(() => {
    if (!opened) return undefined;
    const dialog: OpenDialog = { level, close: () => { close(); } };
    if (dialogs.length === 0) window.addEventListener("keydown", onKeyDown, { capture: true });
    dialogs.push(dialog);
    return () => {
      dialogs.splice(dialogs.indexOf(dialog), 1);
      if (dialogs.length === 0) window.removeEventListener("keydown", onKeyDown, { capture: true });
    };
  }, [opened, level]);
  return { closeOnEscape: false } as const;
};
