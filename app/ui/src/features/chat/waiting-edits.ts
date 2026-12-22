import type { KeptEvent } from "@contracts/chat";
import { useUnsent } from "@shared/chat/use-unsent";
import { useMemo } from "react";

/** An edit of a waiting message that is not saved yet. */
export interface WaitingEdit {
  /** The message as it stood when the edit was opened. */
  readonly was: string;
  /** The number of the conversation's last event then: the message can only have gone out after it. */
  readonly since: number;
  /** The words in the field now. */
  readonly words: string;
}

type WaitingEdits = Readonly<Record<string, WaitingEdit>>;

/** What stands between the texts of messages that went together as one. */
const BETWEEN = "\n\n";
const asPart = (text: string): string => `${BETWEEN}${text}${BETWEEN}`;

/** Whether the conversation holds the message as it was before the edit, on its own or among others that went with it. */
export const wentOut = ({ was, since }: WaitingEdit, events: readonly KeptEvent[]): boolean =>
  was !== "" && events.some(({ seq, event }) => seq > since && event.kind === "message" && event.role === "user" && asPart(event.text).includes(asPart(was)));

const read = (kept: string): WaitingEdits => (kept === "" ? {} : (JSON.parse(kept) as WaitingEdits));
const written = (edits: WaitingEdits): string => (Object.keys(edits).length === 0 ? "" : JSON.stringify(edits));

/** The edits open on a conversation's waiting messages, by message, kept for this tab until each is saved, sent or let go. */
export const useWaitingEdits = (sessionId: string) => {
  const [kept, setKept] = useUnsent(`line.${sessionId}`);
  const edits = useMemo(() => read(kept), [kept]);
  return {
    edits,
    keep: (id: string, edit: WaitingEdit) => { setKept((now) => written({ ...read(now), [id]: edit })); },
    letGo: (ids: readonly string[]) => { setKept((now) => written(Object.fromEntries(Object.entries(read(now)).filter(([id]) => !ids.includes(id))))); },
  };
};
