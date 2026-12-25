import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "./ConfirmButton";
import { useHeldWords } from "./held-words";
import { useWhileShown } from "../hooks/use-while-shown";

/**
 * Keeps a dialog from losing what is typed in it: `close` closes it at once while nothing is typed,
 * and asks first otherwise. A move that would take it away asks too.
 */
export const useUnsaved = (onClose: () => void) => {
  const { t } = useTranslation();
  const [holds, setHolds] = useState(false);
  const [asking, setAsking] = useState(false);
  useHeldWords(holds);
  const setTyped = useCallback((isTyped: boolean) => {
    setHolds(isTyped);
    // With nothing left to lose there is nothing to ask, even when the question is up already.
    if (!isTyped) setAsking(false);
  }, []);
  /** Closes it whatever is typed: it was saved, or the person let it go. */
  const done = useWhileShown(() => {
    setTyped(false);
    onClose();
  });
  return {
    setTyped,
    done,
    close: () => { if (holds) setAsking(true); else onClose(); },
    // Mounted once it asks, so it lies over the dialog it asks about.
    question: asking ? <ConfirmDialog opened title={t("unsaved.title")} body={t("unsaved.body")} action={t("unsaved.action")} onClose={() => { setAsking(false); }} onConfirm={done} /> : null,
  };
};
