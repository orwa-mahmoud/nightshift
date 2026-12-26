import type { AskAbout, AskAnswer } from "@contracts/catalog";
import type { ChatEvent, KeptEvent, RewindWay, SentAttachment, SwitchPart } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";

/** One tool call and, once it has ended, how. */
export interface ToolCall {
  readonly id: string;
  readonly name: string;
  readonly input: unknown;
  /** When it was called. */
  readonly at: string;
  /** Null while it runs, and for good when its turn ended first. */
  readonly result: { readonly isError: boolean; readonly text: string; readonly at: string } | null;
  readonly running: boolean;
}

/** One stretch of the agent's work: what it thought, what it said, and the tools it then called. */
export interface AgentBlock {
  readonly kind: "agent";
  readonly key: string;
  /** The number of the event the stretch opens with; null while nothing of it is kept yet. */
  readonly seq: number | null;
  readonly at: string;
  readonly thinking: readonly string[];
  readonly text: string;
  readonly tools: readonly ToolCall[];
  /** Still being written: its text and thinking may grow. */
  readonly live: boolean;
}

export type ThreadNote =
  | { readonly note: "compaction"; readonly summary: string }
  | { readonly note: "switch"; readonly what: SwitchPart; readonly from: string; readonly to: string }
  | { readonly note: "interrupted" }
  | { readonly note: "failed"; readonly text: string }
  | { readonly note: "error"; readonly text: string }
  /** The agent refused the turn until it is signed in. */
  | { readonly note: "signIn" }
  /** The agent refused the turn until the person tells it to trust the folder. */
  | { readonly note: "trust"; readonly folder: string; readonly command: string }
  | { readonly note: "asked"; readonly text: string }
  /** The conversation carries on from an earlier message of the conversation `from`. */
  | { readonly note: "rewind"; readonly from: string; readonly how: RewindWay }
  /** A change the person was asked about: what it was, how they answered, and whether it was made. */
  | { readonly note: "approval"; readonly action: string; readonly description: string; readonly about: AskAbout; readonly answer: AskAnswer; readonly done: boolean; readonly said: string | null }
  /** From here the agent acts as this character, or as none: its name, agent and model as they were then. */
  | { readonly note: "character"; readonly character: string | null; readonly name: string | null; readonly host: string; readonly model: string | null }
  /** From here the agent works with these chosen skills, in its own plan mode or out of it. */
  | { readonly note: "planning"; readonly planMode: boolean; readonly skills: readonly SkillRef[] }
  /** The person accepted this plan. */
  | { readonly note: "plan"; readonly plan: string };

export type ThreadItem =
  | {
      readonly kind: "person";
      readonly key: string;
      readonly seq: number;
      readonly at: string;
      readonly text: string;
      /** What the message carried, and how each went to the agent. */
      readonly attachments: readonly SentAttachment[];
    }
  | AgentBlock
  | ({ readonly kind: "note"; readonly key: string; readonly at: string } & ThreadNote);

interface OpenBlock {
  key: string;
  seq: number | null;
  at: string;
  thinking: string[];
  text: string;
  tools: ToolCall[];
}

/**
 * A conversation's kept events as the thread a person reads: their own messages, the agent's work
 * in stretches, and quiet notes. `partial` and `thinking` are the reply and the thought still
 * arriving, which join the stretch in hand.
 */
export const threadOf = (events: readonly KeptEvent[], partial = "", thinking = ""): ThreadItem[] => {
  const items: ThreadItem[] = [];
  let block: OpenBlock | null = null;
  /** The person's latest message and its turn, which that turn's attachments belong to. */
  let person: { index: number; turn: number } | null = null;
  /** Where each tool call sits, so its result finds it whichever stretch it is in. */
  const calls = new Map<string, { block: OpenBlock; index: number }>();
  /** The calls no result has come for yet. */
  const running = new Set<string>();
  const close = (): void => {
    if (block !== null) items.push({ kind: "agent", key: block.key, seq: block.seq, at: block.at, thinking: block.thinking, text: block.text, tools: block.tools, live: false });
    block = null;
  };
  const open = (kept: Pick<KeptEvent, "seq" | "at">): OpenBlock => {
    block ??= { key: `a${String(kept.seq)}`, seq: kept.seq, at: kept.at, thinking: [], text: "", tools: [] };
    return block;
  };
  /** The stretch a reply or a thought goes into: a new one after text or tools, the open one when it holds only thinking. */
  const next = (kept: KeptEvent): OpenBlock => {
    if (block !== null && (block.text !== "" || block.tools.length > 0)) close();
    return open(kept);
  };
  const note = (kept: KeptEvent, what: ThreadNote): void => {
    close();
    items.push({ kind: "note", key: `n${String(kept.seq)}`, at: kept.at, ...what });
  };
  const asksThePerson = (): boolean => {
    const last = items.at(-1);
    return block === null && last?.kind === "note" && (last.note === "signIn" || last.note === "trust");
  };
  /** Brings a call to where it stands now, whichever stretch it is in; it runs no more. */
  const settle = (id: string, result: ToolCall["result"]): void => {
    running.delete(id);
    const found = calls.get(id);
    const call = found?.block.tools[found.index];
    if (found !== undefined && call !== undefined) found.block.tools[found.index] = { ...call, result, running: false };
  };
  /** The turn is over, and with it every call still without a result. */
  const turnOver = (): void => {
    for (const id of running) settle(id, null);
  };
  /** The host says it compacted, then gives the summary: one line for both. */
  const compacted = (kept: KeptEvent, event: Extract<ChatEvent, { kind: "compaction" }>): void => {
    const last = items.at(-1);
    if (block === null && last?.kind === "note" && last.note === "compaction" && last.summary === "" && event.summary !== "") {
      items[items.length - 1] = { ...last, summary: event.summary };
      return;
    }
    note(kept, { note: "compaction", summary: event.summary });
  };
  /** The files a turn carried join the person's message that opened it. */
  const attach = (kept: KeptEvent, event: Extract<ChatEvent, { kind: "attachments" }>): void => {
    if (person?.turn !== kept.turn) return;
    const said = items[person.index];
    if (said?.kind === "person") items[person.index] = { ...said, attachments: event.items };
  };
  const take = (kept: KeptEvent, event: ChatEvent): void => {
    switch (event.kind) {
      case "message":
        if (event.role === "user") {
          close();
          person = { index: items.length, turn: kept.turn };
          items.push({ kind: "person", key: `p${String(kept.seq)}`, seq: kept.seq, at: kept.at, text: event.text, attachments: [] });
          return;
        }
        next(kept).text = event.text;
        return;
      case "thinking":
        next(kept).thinking.push(event.text);
        return;
      case "tool-call": {
        const into = open(kept);
        calls.set(event.id, { block: into, index: into.tools.length });
        into.tools.push({ id: event.id, name: event.name, input: event.input, at: kept.at, result: null, running: true });
        running.add(event.id);
        return;
      }
      case "tool-result":
        settle(event.id, { isError: event.isError, text: event.text, at: kept.at });
        return;
      case "compaction":
        compacted(kept, event);
        return;
      case "switch":
        note(kept, { note: "switch", what: event.what, from: event.from, to: event.to });
        return;
      case "interrupted":
        turnOver();
        if (event.text.trim() !== "") next(kept).text = event.text;
        note(kept, { note: "interrupted" });
        return;
      case "turn-end":
        turnOver();
        // A turn refused until the person acts already says so, with what to do about it.
        if (event.isError && !asksThePerson()) note(kept, { note: "failed", text: event.text });
        else close();
        return;
      case "sign-in-needed":
        note(kept, { note: "signIn" });
        return;
      case "trust-needed":
        note(kept, { note: "trust", folder: event.folder, command: event.command });
        return;
      case "error":
        note(kept, { note: "error", text: event.message });
        return;
      case "rewind":
        note(kept, { note: "rewind", from: event.from, how: event.how });
        return;
      case "character":
        note(kept, { note: "character", character: event.character, name: event.name, host: event.host, model: event.model });
        return;
      case "planning":
        note(kept, { note: "planning", planMode: event.planMode, skills: event.skills });
        return;
      case "plan-accepted":
        note(kept, { note: "plan", plan: event.plan });
        return;
      case "approval":
        note(kept, { note: "approval", action: event.key, description: event.description, about: event.about, answer: event.answer, done: event.done, said: event.said });
        return;
      case "attachments":
        attach(kept, event);
        return;
      case "permission-request":
      case "question":
      case "ask-closed":
      case "state":
      case "text-delta":
      case "thinking-delta":
      case "line":
      case "context":
      case "host-turn":
        return;
    }
  };
  for (const kept of events) take(kept, kept.event);
  const open_ = block as OpenBlock | null;
  if (partial !== "" || thinking !== "") {
    const at = events.at(-1)?.at ?? "";
    const startsAnother = open_ !== null && (open_.text !== "" || (open_.tools.length > 0 && thinking !== ""));
    if (startsAnother) close();
    const live = (block as OpenBlock | null) ?? { key: `live${String(events.length)}`, seq: null, at, thinking: [], text: "", tools: [] };
    items.push({ kind: "agent", key: live.key, seq: live.seq, at: live.at, thinking: thinking === "" ? live.thinking : [...live.thinking, thinking], text: partial, tools: live.tools, live: true });
    return items;
  }
  close();
  return items;
};
