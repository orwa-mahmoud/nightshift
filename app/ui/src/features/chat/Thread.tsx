import { ATTACHMENT_DELIVERIES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Blockquote, Button, Group, Stack, Text, Textarea, Tooltip, VisuallyHidden } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { excerptOf, parseMessage, type ReplyTarget } from "@shared/chat/quoting";
import { useFormat } from "@shared/format";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { useLessMotion } from "@shared/settings/use-settings";
import { withKeys } from "@shared/ui/keys";
import { writeOn } from "@shared/ui/write-on";
import { IconArrowBackUp, IconPencil, IconQuote } from "@tabler/icons-react";
import { memo, type ReactNode, type Ref, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AttachmentChip } from "./attachments";
import classes from "./chat.module.css";
import type { AgentBlock, ThreadItem } from "./chat-thread";
import { ToolCalls } from "./ToolCalls";
import { ReadAloudButton } from "./voice/ReadAloud";
import { ThreadNote } from "./ThreadNote";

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
  /** The words selected in this message; null while none are. */
  readonly selected: string | null;
  readonly highlighted: boolean;
  readonly onQuoted: () => void;
}

/** One stretch of the agent's work. Only a message that changed is drawn again, as another one grows letter by letter. */
const Agent = memo(function Agent({ block, host, links, showTools, readKey, actions, selected, highlighted, onQuoted }: Readonly<{ block: AgentBlock; host: string; links: BlockContext; showTools: boolean; readKey: string | undefined } & MessageProps>) {
  const { t } = useTranslation(NAMESPACES.chat);
  const name = useAgentTitle()(host);
  const { seq } = block;
  const said = !block.live && block.text !== "" && seq !== null;
  // An agent answers in Markdown: its emphasis, code and lists are drawn, and its line breaks kept.
  const written = useMemo(() => parseBlocks(block.text), [block.text]);
  const tools = showTools ? block.tools : [];
  if (block.text === "" && block.thinking.length === 0 && tools.length === 0) return null;
  return (
    <div className={classes.agent} data-testid="chat-agent" data-live={block.live} {...(seq === null ? {} : { "data-seq": seq })} data-highlighted={highlighted} {...(highlighted ? { style: MARKED } : {})}>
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
          <MessageActions at={block.at} shown={selected !== null}>
            {readKey !== undefined && <ReadAloudButton readKey={readKey} text={block.text} />}
            {actions.onReply !== undefined && act(t("thread.reply"), <IconArrowBackUp size={ICON} />, () => actions.onReply?.({ seq, excerpt: excerptOf(block.text) }), "chat-reply")}
            {actions.onQuote !== undefined && selected !== null && act(t("thread.quote"), <IconQuote size={ICON} />, () => { actions.onQuote?.(selected); onQuoted(); }, "chat-quote")}
          </MessageActions>
        )}
      </Stack>
    </div>
  );
});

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
const Person = memo(function Person({ item, sessionId, actions, selected, highlighted, onQuoted, onJump }: Readonly<{ item: Extract<ThreadItem, { kind: "person" }>; sessionId: string | null; onJump: (seq: number) => void } & MessageProps>) {
  const { t } = useTranslation(NAMESPACES.chat);
  const parts = parseMessage(item.text);
  const [draft, setDraft] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  // Edit gives way to the form while it is open, so a cancelled or sent edit hands the focus to the Edit that comes back.
  const editButton = useOpenerFocus(draft !== null);
  const sendEdit = (): void => {
    if (draft === null || draft.trim() === "" || actions.onEdit === undefined) return;
    setSending(true);
    void actions
      .onEdit(item.seq, draft.trim())
      .then((went) => { if (went) setDraft(null); })
      .finally(() => { setSending(false); });
  };
  return (
    <div className={classes.person} data-editing={draft !== null} data-testid="chat-person" data-seq={item.seq} data-highlighted={highlighted}>
      <VisuallyHidden>{t("you")}</VisuallyHidden>
      <Stack gap={6} className={classes.bubble} {...(highlighted ? { style: MARKED } : {})}>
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
        <MessageActions at={item.at} shown={selected !== null}>
          {actions.onReply !== undefined && act(t("thread.reply"), <IconArrowBackUp size={ICON} />, () => actions.onReply?.({ seq: item.seq, excerpt: excerptOf(parts.body) }), "chat-reply")}
          {actions.onEdit !== undefined && act(t("thread.edit"), <IconPencil size={ICON} />, () => { setDraft(parts.body); }, "chat-edit-open", editButton)}
          {actions.onQuote !== undefined && selected !== null && act(t("thread.quote"), <IconQuote size={ICON} />, () => { actions.onQuote?.(selected); onQuoted(); }, "chat-quote")}
        </MessageActions>
      )}
    </div>
  );
});

const Note = memo(ThreadNote);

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

/** How many of the last messages are drawn first: more than a screen holds, whichever its size. */
const FIRST_DRAWN = 40;

type Offered = { readonly [Part in "onQuote" | "onReply" | "onEdit"]: ThreadActions[Part] | undefined };

/** What can be done with a message, the same from one drawing to the next for as long as the same things are offered. */
const useSteadyActions = (offered: Offered): ThreadActions => {
  const latest = useRef(offered);
  latest.current = offered;
  const [quotes, replies, edits] = [offered.onQuote !== undefined, offered.onReply !== undefined, offered.onEdit !== undefined];
  return useMemo(
    () => ({
      ...(quotes ? { onQuote: (text: string) => { latest.current.onQuote?.(text); } } : {}),
      ...(replies ? { onReply: (target: ReplyTarget) => { latest.current.onReply?.(target); } } : {}),
      ...(edits ? { onEdit: async (seq: number, text: string) => (await latest.current.onEdit?.(seq, text)) === true } : {}),
    }),
    [quotes, replies, edits],
  );
};

/** A conversation as it happened: the person's messages, the agent's work, and what changed along the way. */
export const Thread = ({ items, sessionId = null, host, connection = null, showTools, links = WEB_LINKS, readKeyOf, onQuote, onReply, onEdit, onOpenSession }: Readonly<Props>) => {
  const root = useRef<HTMLDivElement>(null);
  const [selected, setSelected] = useState<Selected | null>(null);
  const [highlighted, setHighlighted] = useState<number | null>(null);
  const actions = useSteadyActions({ onQuote, onReply, onEdit });
  // The end is where a conversation opens, so it is drawn first, and everything before it without holding up the page.
  const whole = useDeferredValue(true, false);
  const drawn = whole ? items : items.slice(-FIRST_DRAWN);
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

  const lessMotion = useLessMotion();
  /** Bring the message a reply answers into view and mark it for a moment. */
  const jump = useCallback((seq: number): void => {
    const target = root.current?.querySelector<HTMLElement>(`[data-seq="${String(seq)}"]`);
    if (target === null || target === undefined) return;
    target.scrollIntoView({ block: "center", behavior: lessMotion ? "auto" : "smooth" });
    setHighlighted(seq);
  }, [lessMotion]);
  const onQuoted = useCallback(() => { setSelected(null); }, []);
  const shared = (seq: number | null): MessageProps => ({ actions, selected: selected !== null && selected.seq === seq ? selected.text : null, highlighted: highlighted !== null && highlighted === seq, onQuoted });

  return (
    <div ref={root} style={{ display: "contents" }} data-testid="chat-thread">
      {drawn.map((item) => {
        if (item.kind === "person") return <Person key={item.key} item={item} sessionId={sessionId} onJump={jump} {...shared(item.seq)} />;
        if (item.kind === "agent") return <Agent key={item.key} block={item} host={host} links={links} showTools={showTools} readKey={readKeyOf?.(item.key)} {...shared(item.seq)} />;
        return <Note key={item.key} item={item} host={host} connection={connection} links={links} onOpenSession={onOpenSession} />;
      })}
    </div>
  );
};
