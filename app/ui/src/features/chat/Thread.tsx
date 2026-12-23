import { ATTACHMENT_DELIVERIES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Blockquote, Button, Group, Stack, Text, Textarea, Tooltip, VisuallyHidden } from "@mantine/core";
import { useAgentTitle, useModelName } from "@shared/agents/use-agents";
import { useConnectionLabel } from "@shared/agents/use-seat-name";
import { usePlainView } from "@shared/characters/characters";
import { excerptOf, parseMessage, type ReplyTarget } from "@shared/chat/quoting";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { withKeys } from "@shared/ui/keys";
import { writeOn } from "@shared/ui/write-on";
import { IconArrowBackUp, IconPencil, IconQuote } from "@tabler/icons-react";
import { type ReactNode, type Ref, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { ApprovalNote } from "./ApprovalNote";
import { AttachmentChip } from "./attachments";
import classes from "./chat.module.css";
import type { AgentBlock, ThreadItem } from "./chat-thread";
import { SignInNote } from "./SignInNote";
import { TrustNote } from "./TrustNote";
import { ToolCalls } from "./ToolCalls";
import { ReadAloudButton } from "./voice/ReadAloud";

/** How long the message a reply's link jumped to stays marked. */
const HIGHLIGHT_MS = 2000;
/** The mark around that message. */
const MARKED = { outline: "2px solid var(--mantine-primary-color-filled)", outlineOffset: 2 } as const;
const ICON = 14;

/** What a person can do with the messages of a thread; a part left out is not offered. */
export interface ThreadActions {
  /** Add the selected words to the composer as a quote. */
  readonly onQuote?: (text: string) => void;
  /** Answer one message; the composer names it. */
  readonly onReply?: (target: ReplyTarget) => void;
  /** Carry the conversation on from one of the person's own messages with other words; says whether it went. */
  readonly onEdit?: (seq: number, text: string) => Promise<boolean>;
  /** Open the conversation this one carries on from. */
  readonly onOpenSession?: (sessionId: string) => void;
}

/** The words selected inside one message, when a selection lies wholly in it. */
interface Selected {
  readonly seq: number;
  readonly text: string;
}

const messageOf = (node: Node | null): HTMLElement | null => {
  const element = node instanceof HTMLElement ? node : (node?.parentElement ?? null);
  return element?.closest<HTMLElement>("[data-seq]") ?? null;
};

const selectedIn = (root: HTMLElement | null): Selected | null => {
  const selection = window.getSelection();
  const text = selection?.toString().trim() ?? "";
  if (selection === null || selection.isCollapsed || text === "") return null;
  const from = messageOf(selection.anchorNode);
  if (from === null || from !== messageOf(selection.focusNode) || root?.contains(from) !== true) return null;
  const seq = Number(from.dataset.seq);
  return Number.isInteger(seq) ? { seq, text } : null;
};

/** What the agent thought, folded away until asked for. Plain text: nothing in it is run or drawn as markup. */
const Thinking = ({ thoughts, live }: Readonly<{ thoughts: readonly string[]; live: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (thoughts.length === 0) return null;
  return (
    <details data-testid="chat-thinking">
      <Text component="summary" size="xs" c="dimmed" style={{ cursor: "pointer" }}>
        {live ? t("thread.thinkingNow") : t("thread.thinking")}
      </Text>
      <Text size="xs" c="dimmed" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} mt={4}>
        {thoughts.join("\n\n")}
      </Text>
    </details>
  );
};

/**
 * When a message was sent and what can be done with it, shown while the message is in hand. The
 * selection is kept while a button is pressed, so a quote takes the words that were selected.
 */
const MessageActions = ({ at, shown, children }: Readonly<{ at: string; shown: boolean; children: ReactNode }>) => {
  const format = useFormat();
  return (
    <Group gap={2} className={classes.actions} data-shown={shown} data-testid="chat-message-actions" onMouseDown={(event) => { event.preventDefault(); }}>
      {children}
      {at !== "" && (
        <Text size="xs" c="dimmed" px={4}>
          {format.dateTime(at)}
        </Text>
      )}
    </Group>
  );
};

const act = (label: string, icon: ReactNode, onClick: () => void, testId: string, ref?: Ref<HTMLButtonElement>) => (
  <Tooltip key={testId} label={label}>
    <ActionIcon ref={ref} size="sm" variant="subtle" color="gray" aria-label={label} onClick={onClick} data-testid={testId}>
      {icon}
    </ActionIcon>
  </Tooltip>
);

interface MessageProps {
  readonly actions: ThreadActions;
  readonly selected: Selected | null;
  readonly highlighted: number | null;
  readonly onQuoted: () => void;
}

const Agent = ({ block, host, links, showTools, readKey, actions, selected, highlighted, onQuoted }: Readonly<{ block: AgentBlock; host: string; links: BlockContext; showTools: boolean; readKey: string | undefined } & MessageProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const name = useAgentTitle()(host);
  const { seq } = block;
  const said = !block.live && block.text !== "" && seq !== null;
  // An agent answers in Markdown: its emphasis, code and lists are drawn, and its line breaks kept.
  const written = useMemo(() => parseBlocks(block.text), [block.text]);
  const tools = showTools ? block.tools : [];
  if (block.text === "" && block.thinking.length === 0 && tools.length === 0) return null;
  const quotes = seq !== null && selected?.seq === seq;
  return (
    <div className={classes.agent} data-testid="chat-agent" data-live={block.live} {...(seq === null ? {} : { "data-seq": seq })} data-highlighted={seq !== null && highlighted === seq} {...(seq !== null && highlighted === seq ? { style: MARKED } : {})}>
      <Stack gap={6}>
        <VisuallyHidden>{name}</VisuallyHidden>
        <Thinking thoughts={block.thinking} live={block.live && block.text === ""} />
        {block.text !== "" && (
          <div data-testid="chat-agent-text" style={{ overflowWrap: "anywhere" }}>
            <Blocks blocks={written} context={links} />
          </div>
        )}
        <ToolCalls tools={tools} />
        {said && (
          <MessageActions at={block.at} shown={quotes}>
            {readKey !== undefined && <ReadAloudButton readKey={readKey} text={block.text} />}
            {actions.onReply !== undefined && act(t("thread.reply"), <IconArrowBackUp size={ICON} />, () => actions.onReply?.({ seq, excerpt: excerptOf(block.text) }), "chat-reply")}
            {actions.onQuote !== undefined && quotes && act(t("thread.quote"), <IconQuote size={ICON} />, () => { actions.onQuote?.(selected.text); onQuoted(); }, "chat-quote")}
          </MessageActions>
        )}
      </Stack>
    </div>
  );
};

/** What one of the person's messages carried: an image the agent saw, or a file or record it was given by path. */
const Carried = ({ item, sessionId }: Readonly<{ item: Extract<ThreadItem, { kind: "person" }>; sessionId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (item.attachments.length === 0) return null;
  return (
    <Group gap={6} data-testid="chat-carried">
      {item.attachments.map((attachment) => (
        <AttachmentChip key={attachment.id} attachment={attachment} sessionId={attachment.delivery === ATTACHMENT_DELIVERIES.image ? sessionId : null} status={attachment.delivery === ATTACHMENT_DELIVERIES.path ? t("attachments.byPath") : null} />
      ))}
    </Group>
  );
};

/** One of the person's messages: what it answers, what it quotes, their words, what it carried, and what can be done with it. */
const Person = ({ item, sessionId, actions, selected, highlighted, onQuoted, onJump }: Readonly<{ item: Extract<ThreadItem, { kind: "person" }>; sessionId: string | null; onJump: (seq: number) => void } & MessageProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const parts = parseMessage(item.text);
  const quotes = selected?.seq === item.seq;
  const [draft, setDraft] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  // Edit gives way to the form while it is open, so a cancelled or sent edit hands the focus to the Edit that comes back.
  const editButton = useRef<HTMLButtonElement>(null);
  useReturnFocus(draft !== null, () => editButton.current);
  const sendEdit = (): void => {
    if (draft === null || draft.trim() === "" || actions.onEdit === undefined) return;
    setSending(true);
    void actions
      .onEdit(item.seq, draft.trim())
      .then((went) => { if (went) setDraft(null); })
      .finally(() => { setSending(false); });
  };
  return (
    <div className={classes.person} data-editing={draft !== null} data-testid="chat-person" data-seq={item.seq} data-highlighted={highlighted === item.seq}>
      <VisuallyHidden>{t("you")}</VisuallyHidden>
      <Stack gap={6} className={classes.bubble} {...(highlighted === item.seq ? { style: MARKED } : {})}>
        {parts.reply !== null && (
          <Anchor component="button" type="button" size="xs" ta="start" onClick={() => { if (parts.reply !== null) onJump(parts.reply.seq); }} data-testid="chat-reply-link" style={{ overflowWrap: "anywhere" }}>
            {t("thread.inReplyTo", { excerpt: parts.reply.excerpt })}
          </Anchor>
        )}
        {withKeys(parts.quotes, (quote) => quote).map(({ key, item: quote }) => (
          <Blockquote key={key} dir="auto" p="xs" radius="sm" data-testid="chat-quoted" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere", fontSize: "var(--mantine-font-size-sm)" }}>
            {quote}
          </Blockquote>
        ))}
        {draft === null ? (
          parts.body !== "" && (
            <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
              {parts.body}
            </Text>
          )
        ) : (
          <Stack gap={6} data-testid="chat-edit">
            <Textarea dir="auto" aria-label={t("thread.editLabel")} value={draft} onChange={(event) => { setDraft(event.currentTarget.value); }} autosize minRows={1} maxRows={8} ref={writeOn} />
            <Text size="xs" c="dimmed">
              {t("thread.editHint")}
            </Text>
            <Group gap="xs" justify="flex-end">
              <Button size="compact-sm" variant="default" onClick={() => { setDraft(null); }}>
                {t("thread.editCancel")}
              </Button>
              <Button size="compact-sm" loading={sending} disabled={draft.trim() === ""} onClick={sendEdit}>
                {t("thread.editSend")}
              </Button>
            </Group>
          </Stack>
        )}
        <Carried item={item} sessionId={sessionId} />
      </Stack>
      {draft === null && (
        <MessageActions at={item.at} shown={quotes}>
          {actions.onReply !== undefined && act(t("thread.reply"), <IconArrowBackUp size={ICON} />, () => actions.onReply?.({ seq: item.seq, excerpt: excerptOf(parts.body) }), "chat-reply")}
          {actions.onEdit !== undefined && act(t("thread.edit"), <IconPencil size={ICON} />, () => { setDraft(parts.body); }, "chat-edit-open", editButton)}
          {actions.onQuote !== undefined && quotes && act(t("thread.quote"), <IconQuote size={ICON} />, () => { actions.onQuote?.(selected.text); onQuoted(); }, "chat-quote")}
        </MessageActions>
      )}
    </div>
  );
};

type ChatT = TFunction<typeof NAMESPACES.chat>;
type NoteItem = Extract<ThreadItem, { kind: "note" }>;

/** The character the agent acts as from here, or that it acts as none. */
const characterText = (t: ChatT, item: Extract<NoteItem, { note: "character" }>): string =>
  item.character === null ? t("thread.character.none") : t("thread.character.now", { name: item.name ?? item.character });

/** The names a note gives what switched: an agent by its title, a connection by the person's name for it, a model by the name its agent lists. */
interface Names {
  readonly agent: (host: string) => string;
  readonly connection: (id: string) => string;
  readonly model: (id: string) => string;
}

/** What a plain note says: the part that switched, that the turn was interrupted or failed, or its own text. */
const noteText = (t: ChatT, item: Exclude<NoteItem, { note: "compaction" | "character" | "rewind" | "signIn" | "trust" | "approval" }>, names: Names): string => {
  const named = (value: string) => {
    if (value === "") return t("thread.theDefault");
    if (item.note !== "switch") return value;
    switch (item.what) {
      case "host":
        return names.agent(value);
      case "connection":
        return names.connection(value);
      case "model":
        return names.model(value);
      default:
        return value;
    }
  };
  switch (item.note) {
    case "switch":
      return t(`thread.switch.${item.what}`, { from: named(item.from), to: named(item.to) });
    case "interrupted":
      return t("thread.interrupted");
    case "failed":
      return t("thread.failed", { text: item.text });
    default:
      return item.text;
  }
};

/**
 * The agent began acting as a character, or as none, under the name the character had then. In
 * plain view the line names the agent and model instead, and nothing of the character.
 */
const CharacterNote = ({ item }: Readonly<{ item: Extract<NoteItem, { note: "character" }> }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const plain = usePlainView();
  const title = useAgentTitle();
  const model = useModelName();
  const seat = [title(item.host), ...(item.model === null || item.model === "" ? [] : [model(item.model)])].join(" · ");
  const said = plain ? t("thread.character.plain", { seat }) : characterText(t, item);
  return (
    <Text size="xs" c="dimmed" data-testid="chat-note" data-note="character" data-character={plain ? undefined : (item.character ?? "")} style={{ overflowWrap: "anywhere" }}>
      {said}
    </Text>
  );
};

/** A quiet line in the thread: something happened to the conversation, and nobody said it. */
const Note = ({ item, host, connection, links, onOpenSession }: Readonly<{ item: NoteItem; host: string; connection: string | null; links: BlockContext; onOpenSession: ((sessionId: string) => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agent = useAgentTitle();
  const model = useModelName();
  const connectionLabel = useConnectionLabel();
  if (item.note === "compaction") {
    return item.summary === "" ? (
      <Text size="xs" c="dimmed" data-testid="chat-note" data-note="compaction">
        {t("thread.compacted")}
      </Text>
    ) : (
      <details data-testid="chat-note" data-note="compaction">
        <Text component="summary" size="xs" c="dimmed" style={{ cursor: "pointer" }}>
          {t("thread.compacted")}
        </Text>
        <Text size="xs" c="dimmed" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} mt={4}>
          {item.summary}
        </Text>
      </details>
    );
  }
  if (item.note === "signIn") return <SignInNote host={host} connection={connection} links={links} />;
  if (item.note === "trust") return <TrustNote host={host} folder={item.folder} command={item.command} />;
  if (item.note === "character") return <CharacterNote item={item} />;
  if (item.note === "approval") return <ApprovalNote item={item} />;
  if (item.note === "rewind") {
    return (
      <Text size="xs" c="dimmed" data-testid="chat-note" data-note="rewind" data-how={item.how} style={{ overflowWrap: "anywhere" }}>
        {t(`thread.rewind.${item.how}`)}{" "}
        {onOpenSession !== undefined && (
          <Anchor component="button" type="button" size="xs" onClick={() => { onOpenSession(item.from); }}>
            {t("thread.rewind.open")}
          </Anchor>
        )}
      </Text>
    );
  }
  const said = noteText(t, item, { agent, connection: (id) => connectionLabel(host, id), model });
  return (
    <Text size="xs" c={item.note === "error" || item.note === "failed" ? "red" : "dimmed"} data-testid="chat-note" data-note={item.note} style={{ overflowWrap: "anywhere" }}>
      {said}
    </Text>
  );
};

interface Props extends ThreadActions {
  readonly items: readonly ThreadItem[];
  /** The conversation the thread is, which serves the images its messages carried. */
  readonly sessionId?: string | null;
  /** The agent the conversation runs on now. */
  readonly host: string;
  /** The connection it runs on; null is the agent's default. */
  readonly connection?: string | null;
  /** Whether the tools the agent called are shown. */
  readonly showTools: boolean;
  /** Where the links an agent writes lead. */
  readonly links?: BlockContext;
  /** The name a finished reply is read aloud under; none where nothing can be read. */
  readonly readKeyOf?: (key: string) => string;
}

/** Without a window to move, a reply links only to the web. */
const WEB_LINKS: BlockContext = {};

/** A conversation as it happened: the person's messages, the agent's work, and what changed along the way. */
export const Thread = ({ items, sessionId = null, host, connection = null, showTools, links = WEB_LINKS, readKeyOf, onQuote, onReply, onEdit, onOpenSession }: Readonly<Props>) => {
  const root = useRef<HTMLDivElement>(null);
  const [selected, setSelected] = useState<Selected | null>(null);
  const [highlighted, setHighlighted] = useState<number | null>(null);
  const actions: ThreadActions = {
    ...(onQuote === undefined ? {} : { onQuote }),
    ...(onReply === undefined ? {} : { onReply }),
    ...(onEdit === undefined ? {} : { onEdit }),
  };
  const readSelection = useCallback(() => { setSelected(selectedIn(root.current)); }, []);

  // A selection ends with the mouse or the keyboard anywhere in the thread; neither makes the thread a control.
  useEffect(() => {
    const node = root.current;
    if (node === null) return undefined;
    node.addEventListener("mouseup", readSelection);
    node.addEventListener("keyup", readSelection);
    return () => {
      node.removeEventListener("mouseup", readSelection);
      node.removeEventListener("keyup", readSelection);
    };
  }, [readSelection]);

  useEffect(() => {
    if (highlighted === null) return undefined;
    const timer = window.setTimeout(() => { setHighlighted(null); }, HIGHLIGHT_MS);
    return () => { window.clearTimeout(timer); };
  }, [highlighted]);

  /** Bring the message a reply answers into view and mark it for a moment. */
  const jump = (seq: number): void => {
    const target = root.current?.querySelector<HTMLElement>(`[data-seq="${String(seq)}"]`);
    if (target === null || target === undefined) return;
    target.scrollIntoView({ block: "center", behavior: "smooth" });
    setHighlighted(seq);
  };
  const shared = { actions, selected, highlighted, onQuoted: () => { setSelected(null); } };

  return (
    <div ref={root} style={{ display: "contents" }} data-testid="chat-thread">
      {items.map((item) => {
        if (item.kind === "person") return <Person key={item.key} item={item} sessionId={sessionId} onJump={jump} {...shared} />;
        if (item.kind === "agent") return <Agent key={item.key} block={item} host={host} links={links} showTools={showTools} readKey={readKeyOf?.(item.key)} {...shared} />;
        return <Note key={item.key} item={item} host={host} connection={connection} links={links} onOpenSession={onOpenSession} />;
      })}
    </div>
  );
};
