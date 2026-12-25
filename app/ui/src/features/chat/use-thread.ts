import type { KeptEvent } from "@contracts/chat";
import { useSteady } from "@shared/hooks/use-steady";
import { useMemo } from "react";
import { type ThreadItem, threadOf } from "./chat-thread";

/**
 * A conversation's thread as its reply arrives. What did not change since the last piece is the same
 * item as before, so in a conversation of thousands of messages only the one being written is drawn again.
 */
export const useThread = (events: readonly KeptEvent[], partial: string, thinking: string): readonly ThreadItem[] =>
  useSteady(useMemo(() => threadOf(events, partial, thinking), [events, partial, thinking]));
