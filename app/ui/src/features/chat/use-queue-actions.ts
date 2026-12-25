import { ACTION_KINDS, type ArgumentField, NO_ARGUMENTS } from "@contracts/catalog";
import { type MessageQueue, QUEUE_MODES, type QueueChange } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import type { ActionDefinition } from "@shared/catalog/catalog";
import { enumOf, requiredTextArgument, textArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { onSession } from "./on-session";
import { changeQueue, modeOf } from "./queue-changes";

/** Lets an agent work a session's line through the catalog, as the screen does. */
export const useQueueActions = (sessionId: string | null, queue: MessageQueue | null): void => {
  const queryClient = useQueryClient();
  const ids = (queue?.messages ?? []).map((message) => message.id);
  const revision = queue?.revision ?? 0;
  const idOf: ArgumentField = { type: "string", enum: enumOf(ids), description: "The waiting message." };
  const run = async (change: QueueChange) => {
    if (sessionId === null) throw new Error("no conversation is open");
    const result = await changeQueue(sessionId, change);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    return result;
  };
  const define = (key: string, description: string, properties: Readonly<Record<string, ArgumentField>>, required: readonly string[], change: (args: Readonly<Record<string, unknown>>) => QueueChange, needsMessage: boolean): ActionDefinition => ({
    descriptor: { key, kind: ACTION_KINDS.write, description, arguments: { type: "object", properties, required, additionalProperties: false }, ...onSession(sessionId) },
    isAvailable: () => sessionId !== null && (!needsMessage || ids.length > 0),
    run: (args: Readonly<Record<string, unknown>>) => run(change(args)),
  });
  const deps = [sessionId, ids.join("|"), revision];
  useAction(
    () => ({
      descriptor: { key: "chat.queue.list", kind: ACTION_KINDS.read, description: "List the messages waiting in the open conversation's line, in the order they will be sent.", arguments: NO_ARGUMENTS, ...onSession(sessionId) },
      isAvailable: () => sessionId !== null,
      run: () => queue ?? { revision: 0, mode: QUEUE_MODES.each, messages: [] },
    }),
    deps,
  );
  useAction(() => define("chat.queue.add", "Add a message to the end of the open conversation's line; it is sent when its turn comes.", { text: { type: "string", description: "The message." } }, ["text"], (args) => ({ op: "add", text: requiredTextArgument(args, "text") }), false), deps);
  useAction(() => define("chat.queue.edit", "Change the text of a waiting message.", { id: idOf, text: { type: "string", description: "The new text." } }, ["id", "text"], (args) => ({ op: "edit", id: requiredTextArgument(args, "id"), text: textArgument(args.text), revision }), true), deps);
  useAction(() => define("chat.queue.remove", "Take a waiting message out of the line without sending it.", { id: idOf }, ["id"], (args) => ({ op: "remove", id: requiredTextArgument(args, "id"), revision }), true), deps);
  useAction(() => define("chat.queue.reorder", "Move a waiting message to another place in the line.", { id: idOf, to: { type: "number", minimum: 0, description: "Its new place, counted from 0." } }, ["id", "to"], (args) => ({ op: "move", id: requiredTextArgument(args, "id"), to: wholeNumberArgument(args, "to"), revision }), true), deps);
  useAction(() => define("chat.queue.sendNow", "Send a waiting message now: into the running turn where the agent can take it, otherwise next.", { id: idOf }, ["id"], (args) => ({ op: "send-now", id: requiredTextArgument(args, "id"), revision }), true), deps);
  useAction(() => define("chat.queue.mode", "Choose how the waiting messages go: one at the end of each turn, or all of them together as one turn.", { mode: { type: "string", enum: Object.values(QUEUE_MODES), description: "How they go." } }, ["mode"], (args) => ({ op: "mode", mode: modeOf(args.mode), revision }), true), deps);
  useAction(() => define("chat.queue.clear", "Remove every waiting message from the line without sending any.", {}, [], () => ({ op: "clear", revision }), true), deps);
};
