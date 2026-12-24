import type { KeptEvent } from "@contracts/chat";
import { replaceEqualDeep } from "@tanstack/react-query";
import { useMemo, useRef } from "react";
import { type ThreadItem, threadOf } from "./chat-thread";

const EMPTY: readonly ThreadItem[] = [];

/**
 * A conversation's thread as its reply arrives. What did not change since the last piece is the same
 * item as before, so in a conversation of thousands of messages only the one being written is drawn again.
 */
export const useThread = (events: readonly KeptEvent[], partial: string, thinking: string): readonly ThreadItem[] => {
  const before = useRef(EMPTY);
  return useMemo(() => {
    before.current = replaceEqualDeep(before.current, threadOf(events, partial, thinking));
    return before.current;
  }, [events, partial, thinking]);
};
