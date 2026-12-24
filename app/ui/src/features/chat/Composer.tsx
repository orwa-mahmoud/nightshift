import { NAMESPACES } from "@core/constants";
import { ActionIcon, FileButton, Group, Stack, Text, Textarea, Tooltip } from "@mantine/core";
import { IconArrowUp, IconPaperclip, IconPlayerStopFilled, IconX } from "@tabler/icons-react";
import { type ClipboardEvent, type Dispatch, type DragEvent, type KeyboardEvent, type ReactNode, type Ref, type SetStateAction, useState } from "react";
import { useTranslation } from "react-i18next";
import { composeMessage, excerptOf, type ReplyTarget } from "@shared/chat/quoting";
import { DraftAttachmentList, type DraftAttachments } from "./attachments";
import { isComposing } from "@shared/hooks/composing";
import { withKeys } from "@shared/ui/keys";
import { DictationButton, DictationStatus, withWords } from "./voice/Dictation";
import classes from "./chat.module.css";
import { ReadingBar } from "./voice/ReadAloud";
import { useUnsent } from "@shared/chat/use-unsent";
import { useDictation } from "./voice/use-dictation";

/** Whether a drag carries files, as opposed to text or a link. */
const carriesFiles = (event: DragEvent<HTMLElement>): boolean => [...event.dataTransfer.types].includes("Files");

/** What a message being written answers and quotes. */
export interface Attached {
  readonly reply: ReplyTarget | null;
  readonly quotes: readonly string[];
}

export const NOTHING_ATTACHED: Attached = { reply: null, quotes: [] };

/** What is attached now without what went out. */
const without = (now: Attached, sent: Attached): Attached => ({ reply: now.reply === sent.reply ? null : now.reply, quotes: now.quotes.filter((quote) => !sent.quotes.includes(quote)) });

/** One thing attached to the message being written, with a way to take it off again. */
const AttachedLine = ({ text, removeLabel, onRemove, testId }: Readonly<{ text: string; removeLabel: string; onRemove: () => void; testId: string }>) => (
  <Group gap={4} wrap="nowrap" data-testid={testId}>
    <Text size="xs" c="dimmed" truncate style={{ flex: 1, minWidth: 0 }}>
      {text}
    </Text>
    <ActionIcon size="xs" variant="subtle" color="gray" aria-label={removeLabel} onClick={onRemove}>
      <IconX size={12} />
    </ActionIcon>
  </Group>
);

interface ComposerProps {
  /** The conversation it writes to: its id, or what a new one is for. */
  readonly conversation: string;
  /** The field the message is written in. */
  readonly field: Ref<HTMLTextAreaElement>;
  readonly onSend: (text: string, attachments: readonly string[]) => Promise<boolean>;
  readonly busy: boolean;
  /** Why nothing can be sent yet, in words; null when it can. */
  readonly blocked?: ReactNode;
  readonly aside?: ReactNode;
  /** What the conversation runs on, and the way to change it. */
  readonly seat?: ReactNode;
  /** When the conversation asks before a change, and the way to change it. */
  readonly mode?: ReactNode;
  /** Stops the agent; given while it is at work. */
  readonly onStop?: () => void;
  readonly attached: Attached;
  readonly onAttached: Dispatch<SetStateAction<Attached>>;
  /** The files and records the message carries. */
  readonly files: DraftAttachments;
  /** The conversation the attachments belong to, once it has started. */
  readonly sessionId: string | null;
  readonly onFiles: (files: readonly File[]) => void;
  /** The way to attach one of the project's records, for a project's conversation. */
  readonly records?: ReactNode;
}

/**
 * Keeps the text until the message is sent, so a failed send loses nothing. Dictated words join the
 * text, to edit before sending. What the message answers and quotes sits above the text, each with
 * a way to take it off, and goes out as the opening of the message. Files dropped on it, pasted
 * into it or picked join the message as they are attached, each shown with how it goes.
 */
export const Composer = ({ conversation, field, onSend, busy, blocked = null, aside, seat, mode, onStop, attached, onAttached, files, sessionId, onFiles, records }: Readonly<ComposerProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [text, setText] = useUnsent(conversation);
  const [dragging, setDragging] = useState(false);
  /** A message on its way: pressing again sends nothing twice. */
  const [sending, setSending] = useState(false);
  const dictation = useDictation((words) => { setText((current) => withWords(current, words)); });
  const carries = files.items.length > 0;
  const isBlocked = blocked !== null;
  const sendable = (text.trim() !== "" || carries) && files.ready && !isBlocked;
  const send = () => {
    if (!sendable || sending) return;
    const { ids } = files;
    setSending(true);
    void onSend(composeMessage({ ...attached, body: text.trim() }), ids)
      .then((sent) => {
        if (!sent) return;
        // What was typed or attached while it went stays for the next message.
        setText((current) => (current.startsWith(text) ? current.slice(text.length).trimStart() : current));
        onAttached((now) => without(now, attached));
        files.sent(ids);
      })
      .finally(() => { setSending(false); });
  };
  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const pasted = [...event.clipboardData.files];
    if (pasted.length === 0 || isBlocked) return;
    // A screenshot comes as a file alone; words pasted with it still go into the text.
    if (event.clipboardData.getData("text/plain") === "") event.preventDefault();
    onFiles(pasted);
  };
  const onDragOver = (event: DragEvent<HTMLDivElement>) => {
    if (!carriesFiles(event) || isBlocked) return;
    event.preventDefault();
    setDragging(true);
  };
  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    setDragging(false);
    if (!carriesFiles(event) || isBlocked) return;
    event.preventDefault();
    onFiles([...event.dataTransfer.files]);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey && !isComposing(event.nativeEvent)) {
      event.preventDefault();
      send();
    }
  };
  return (
    <div
      onDragOver={onDragOver}
      onDragLeave={() => { setDragging(false); }}
      onDrop={onDrop}
      data-testid="chat-composer"
      data-dragging={dragging}
      className={classes.composer}
    >
      {dragging && (
        <Text size="xs" c="dimmed" ta="center" mb={4}>
          {t("attachments.dropHere")}
        </Text>
      )}
      <ReadingBar />
      <DictationStatus dictation={dictation} />
      {(attached.reply !== null || attached.quotes.length > 0) && (
        <Stack gap={2} mb={4} data-testid="chat-attached">
          {attached.reply !== null && (
            <AttachedLine text={t("compose.replyingTo", { excerpt: attached.reply.excerpt })} removeLabel={t("compose.removeReply")} onRemove={() => { onAttached({ ...attached, reply: null }); }} testId="chat-attached-reply" />
          )}
          {withKeys(attached.quotes, (quote) => quote).map(({ key, item: quote }, index) => (
            <AttachedLine
              key={key}
              text={t("compose.quoted", { excerpt: excerptOf(quote) })}
              removeLabel={t("compose.removeQuote")}
              onRemove={() => { onAttached({ ...attached, quotes: attached.quotes.filter((_, at) => at !== index) }); }}
              testId="chat-attached-quote"
            />
          ))}
        </Stack>
      )}
      <DraftAttachmentList files={files} sessionId={sessionId} />
      {isBlocked && <Text component="div" size="xs" c="dimmed" role="status" data-testid="chat-blocked">{blocked}</Text>}
      {files.stuck && <Text size="xs" c="dimmed" role="status">{t("compose.takeOffFirst")}</Text>}
      <Textarea ref={field} variant="unstyled" dir={text === "" ? undefined : "auto"} placeholder={t("placeholder")} aria-label={t("placeholder")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} onKeyDown={onKeyDown} onPaste={onPaste} autosize minRows={1} maxRows={10} />
      <Group gap={4} wrap="nowrap">
        <FileButton multiple onChange={(picked) => { onFiles(picked); }}>
          {(props) => (
            <Tooltip label={t("attachments.attachFiles")}>
              <ActionIcon {...props} variant="subtle" color="gray" size="lg" aria-label={t("attachments.attachFiles")} disabled={isBlocked}>
                <IconPaperclip size={18} />
              </ActionIcon>
            </Tooltip>
          )}
        </FileButton>
        {records}
        <Group gap={2} wrap="nowrap" className={classes.runs}>
          {seat}
          {mode}
        </Group>
        {aside}
        <DictationButton dictation={dictation} />
        {onStop !== undefined && (
          <Tooltip label={t("actions.stop")}>
            <ActionIcon variant="default" size="lg" radius="xl" aria-label={t("actions.stop")} onClick={onStop}>
              <IconPlayerStopFilled size={16} />
            </ActionIcon>
          </Tooltip>
        )}
        {/* While the agent works and nothing is written, stopping it is the one thing to press. */}
        {(onStop === undefined || sendable || busy) && (
          <Tooltip label={t("send")}>
            <ActionIcon variant="filled" size="lg" radius="xl" aria-label={t("send")} onClick={send} loading={busy} disabled={!sendable}>
              <IconArrowUp size={18} />
            </ActionIcon>
          </Tooltip>
        )}
      </Group>
    </div>
  );
};
