import { type Dispatch, type SetStateAction, useCallback, useEffect, useRef, useState } from "react";
import { reportError } from "../api/report-error";

const keyOf = (conversation: string): string => `nightshift.unsent.${conversation}`;

/** Keeps a text for this tab, answering whether the browser had the room for it. A text without room leaves no older one in its place. */
const keep = (key: string, text: string, isReported: boolean): boolean => {
  try {
    sessionStorage.setItem(key, text);
    return true;
  } catch (error) {
    sessionStorage.removeItem(key);
    if (!isReported) reportError(error, key);
    return false;
  }
};

/**
 * What is written to a conversation and not sent yet, kept for this tab: closing the panel, opening
 * another conversation or loading the page again loses none of it. It moves with a conversation that
 * gets its own id, and goes once it is empty. A change that comes once its box is closed, such as the last
 * words heard or a message that went out, is made to the text as it is kept. A text too long for the browser to keep stays in its box alone.
 */
export const useUnsent = (conversation: string): readonly [string, Dispatch<SetStateAction<string>>] => {
  const [text, setText] = useState(() => sessionStorage.getItem(keyOf(conversation)) ?? "");
  const kept = useRef(conversation);
  /** Whether the text is too long to keep, which is reported once and not at every letter. */
  const isTooLong = useRef(false);
  const isOpen = useRef(true);
  useEffect(() => {
    isOpen.current = true;
    return () => { isOpen.current = false; };
  }, []);
  useEffect(() => {
    if (kept.current !== conversation) sessionStorage.removeItem(keyOf(kept.current));
    kept.current = conversation;
    if (text === "") {
      sessionStorage.removeItem(keyOf(conversation));
      isTooLong.current = false;
    } else isTooLong.current = !keep(keyOf(conversation), text, isTooLong.current);
  }, [conversation, text]);
  const change = useCallback((next: SetStateAction<string>): void => {
    if (isOpen.current) {
      setText(next);
      return;
    }
    const key = keyOf(kept.current);
    const changed = typeof next === "function" ? next(sessionStorage.getItem(key) ?? "") : next;
    if (changed === "") sessionStorage.removeItem(key);
    else keep(key, changed, isTooLong.current);
  }, []);
  return [text, change];
};
