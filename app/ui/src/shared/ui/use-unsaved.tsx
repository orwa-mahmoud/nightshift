import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "./ConfirmButton";

/**
 * Keeps a dialog from losing what is typed in it: `close` closes it at once while nothing is typed,
 * and asks first otherwise. `body` says what would be lost, when there is more to say than that.
 */
export const useUnsaved = (onClose: () => void, body?: string) => {
  const { t } = useTranslation();
  const [typed, setTyped] = useState(false);
  const [asking, setAsking] = useState(false);
  /** Closes it whatever is typed: it was saved, or the person let it go. */
  const done = () => {
    setTyped(false);
    setAsking(false);
    onClose();
  };
  return {
    setTyped,
    done,
    close: () => { if (typed) setAsking(true); else onClose(); },
    // Mounted once it asks, so it lies over the dialog it asks about.
    question: asking ? <ConfirmDialog opened title={t("unsaved.title")} body={body ?? t("unsaved.body")} action={t("unsaved.action")} onClose={() => { setAsking(false); }} onConfirm={done} /> : null,
  };
};
