import { type Dispatch, type SetStateAction, useEffect, useRef, useState } from "react";

const keyOf = (conversation: string): string => `nightshift.unsent.${conversation}`;

/**
 * What is written to a conversation and not sent yet, kept for this tab: closing the panel, opening
 * another conversation or loading the page again loses none of it. It moves with a conversation that
 * gets its own id, and goes once it is empty.
 */
export const useUnsent = (conversation: string): readonly [string, Dispatch<SetStateAction<string>>] => {
  const [text, setText] = useState(() => sessionStorage.getItem(keyOf(conversation)) ?? "");
  const kept = useRef(conversation);
  useEffect(() => {
    if (kept.current !== conversation) sessionStorage.removeItem(keyOf(kept.current));
    kept.current = conversation;
    if (text === "") sessionStorage.removeItem(keyOf(conversation));
    else sessionStorage.setItem(keyOf(conversation), text);
  }, [conversation, text]);
  return [text, setText];
};
