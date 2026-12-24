import { ERROR_CODES } from "@contracts/api";
import type { AttachmentDelivery, AttachmentKind, AttachmentRefusal, ChatAttachment, RecordAttachment } from "@contracts/chat";
import { ATTACHMENT_DELIVERIES, ATTACHMENT_KINDS, ATTACHMENT_REFUSALS, CHAT_PATHS } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Image, Loader, Paper, Stack, Text } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { withPass } from "@shared/api/session";
import { refusedAttachments, removeAttachment } from "@shared/chat/api";
import { useFormat } from "@shared/format";
import { IconFile, IconFileText, IconX } from "@tabler/icons-react";
import { useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

const ICON = 18;
/** The side of an image's preview square. */
const THUMBNAIL = 40;

/** What any attachment, waiting or sent, shows of itself. */
interface Shown {
  readonly id: string;
  readonly kind: AttachmentKind;
  readonly name: string;
  readonly mediaType: string;
  readonly bytes: number;
  readonly record: RecordAttachment | null;
}

/** Whether the server serves the attachment's own image, for its preview. */
const hasImage = (attachment: Shown): boolean => attachment.kind === ATTACHMENT_KINDS.upload && attachment.id !== "" && attachment.mediaType.startsWith("image/");

/** The attachment's own image when the server serves one, else an icon for its kind. */
const Preview = ({ attachment, sessionId }: Readonly<{ attachment: Shown; sessionId: string | null }>) => {
  if (sessionId !== null && hasImage(attachment)) {
    return <Image src={withPass(CHAT_PATHS.attachment(sessionId, attachment.id))} alt={attachment.name} w={THUMBNAIL} h={THUMBNAIL} radius="xs" fit="cover" data-testid="attachment-image" />;
  }
  return attachment.kind === ATTACHMENT_KINDS.record ? <IconFileText size={ICON} /> : <IconFile size={ICON} />;
};

/** The words for how an attachment goes to the agent, or why it cannot. */
export const useAttachmentStatus = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const delivery = (way: AttachmentDelivery): string => (way === ATTACHMENT_DELIVERIES.image ? t("attachments.asImage") : t("attachments.asPath"));
  const refusal = (refused: AttachmentRefusal): string =>
    refused.code === ATTACHMENT_REFUSALS.personLimit ? t("attachments.refusal.person-limit", { limit: format.bytes(refused.limit ?? 0) }) : t(`attachments.refusal.${refused.code}`);
  return {
    delivery,
    refusal,
    /** Why a kept attachment cannot go, else how it goes; null when neither is known yet. */
    of: (attachment: Readonly<{ refusal: AttachmentRefusal | null; delivery: AttachmentDelivery | null }>): string | null => {
      if (attachment.refusal !== null) return refusal(attachment.refusal);
      return attachment.delivery === null ? null : delivery(attachment.delivery);
    },
  };
};

interface ChipProps {
  readonly attachment: Shown;
  /** The conversation that serves the attachment's image; without one no preview is drawn. */
  readonly sessionId: string | null;
  /** How it goes, why it cannot, or what is happening to it. */
  readonly status: string | null;
  /** The status is a problem the person has to act on. */
  readonly problem?: boolean;
  readonly working?: boolean;
  readonly onRemove?: () => void;
}

/** One attachment: its preview or its kind, its name and size, how it goes, and a way to take it off. */
export const AttachmentChip = ({ attachment, sessionId, status, problem = false, working = false, onRemove }: Readonly<ChipProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const details = [
    ...(attachment.record === null ? [] : [t(`attachments.kind.${attachment.record}`)]),
    ...(attachment.bytes > 0 ? [format.bytes(attachment.bytes)] : []),
  ].join(" · ");
  return (
    <Paper withBorder radius="sm" p={4} maw={260} data-testid="attachment" data-problem={problem} style={problem ? { borderColor: "var(--mantine-color-red-5)" } : undefined}>
      <Group gap={6} wrap="nowrap">
        <Preview attachment={attachment} sessionId={sessionId} />
        <Stack gap={0} style={{ minWidth: 0, flex: 1 }}>
          <Text size="xs" fw={500} truncate dir="auto">
            {attachment.name}
          </Text>
          {details !== "" && (
            <Text size="xs" c="dimmed" truncate>
              {details}
            </Text>
          )}
          {status !== null && (
            <Group gap={4} wrap="nowrap">
              {working && <Loader size={10} />}
              <Text size="xs" c={problem ? "red" : "dimmed"} data-testid="attachment-status" style={{ overflowWrap: "anywhere" }}>
                {status}
              </Text>
            </Group>
          )}
        </Stack>
        {onRemove !== undefined && (
          <ActionIcon size="xs" variant="subtle" color="gray" aria-label={t("attachments.remove", { name: attachment.name })} onClick={onRemove} disabled={working} style={{ alignSelf: "flex-start" }}>
            <IconX size={12} />
          </ActionIcon>
        )}
      </Group>
    </Paper>
  );
};

/** Where one attachment of the message being written stands. */
type Stage = "uploading" | "ready" | "removing" | "failed";

/** One attachment of the message being written, before and after the server took it. */
export interface DraftAttachment {
  readonly key: string;
  readonly stage: Stage;
  /** As the server last reported it; its id is empty when the server refused it and kept nothing. Null until it answers. */
  readonly attachment: ChatAttachment | null;
  /** What it is called until the server names it. */
  readonly name: string;
  readonly bytes: number;
  readonly kind: AttachmentKind;
  readonly record: RecordAttachment | null;
  readonly mediaType: string;
  /** Why the last request about it failed, in words; null when it did not. */
  readonly error: string | null;
}

/** Whether the server keeps the attachment, so a message can carry it. */
const kept = (draft: DraftAttachment): draft is DraftAttachment & { attachment: ChatAttachment } => draft.attachment !== null && draft.attachment.id !== "";

/** What attaching one thing came to: the attachment as the server took it, or why it failed, in words. */
export type Attaching = { readonly attachment: ChatAttachment } | { readonly error: string };

interface Started {
  readonly name: string;
  readonly bytes: number;
  readonly kind: AttachmentKind;
  readonly record: RecordAttachment | null;
  readonly mediaType: string;
}

/**
 * The attachments of the message being written: each is sent to the server as it is attached,
 * into the conversation `session` opens, and kept here with what the server said of it.
 */
export const useDraftAttachments = (session: () => Promise<string>, failure: (cause: unknown) => string) => {
  const [items, setItems] = useState<readonly DraftAttachment[]>([]);
  const counter = useRef(0);
  const patch = useCallback((key: string, change: Partial<DraftAttachment>) => {
    setItems((current) => current.map((item) => (item.key === key ? { ...item, ...change } : item)));
  }, []);

  /** Adds one attachment and sends it with `work`; a refusal or a failure stays in place on it. */
  const attach = useCallback(
    async (started: Started, work: (sessionId: string) => Promise<ChatAttachment>): Promise<Attaching> => {
      counter.current += 1;
      const key = `a${String(counter.current)}`;
      setItems((current) => [...current, { key, stage: "uploading", attachment: null, error: null, ...started }]);
      try {
        const attachment = await work(await session());
        patch(key, { stage: "ready", attachment, name: attachment.name });
        return { attachment };
      } catch (cause) {
        const refused = refusedAttachments(cause)?.[0];
        if (refused !== undefined) {
          patch(key, { stage: "ready", attachment: refused });
          return { attachment: refused };
        }
        const error = failure(cause);
        patch(key, { stage: "failed", error });
        return { error };
      }
    },
    [session, failure, patch],
  );

  /** Takes one off; one the server keeps is taken off there first, and stays with the reason when that fails. */
  const takeOff = useCallback(
    async (draft: DraftAttachment) => {
      if (!kept(draft)) {
        setItems((current) => current.filter((item) => item.key !== draft.key));
        return;
      }
      patch(draft.key, { stage: "removing", error: null });
      try {
        await removeAttachment(await session(), draft.attachment.id);
      } catch (cause) {
        // One the server no longer keeps is off already, as after a first try whose answer was lost.
        if (errorCodeOf(cause) !== ERROR_CODES.notFound) {
          patch(draft.key, { stage: "ready", error: failure(cause) });
          return;
        }
      }
      setItems((current) => current.filter((item) => item.key !== draft.key));
    },
    [session, failure, patch],
  );

  /** Marks each attachment a refused message names with how it stands now. */
  const markRefused = useCallback((refused: readonly ChatAttachment[]) => {
    const byId = new Map(refused.map((attachment) => [attachment.id, attachment]));
    setItems((current) => current.map((item) => (item.attachment !== null && byId.has(item.attachment.id) ? { ...item, attachment: byId.get(item.attachment.id) ?? item.attachment } : item)));
  }, []);

  /** Lets go of the attachments a message carried off; one attached since stays for the next. */
  const sent = useCallback((ids: readonly string[]) => {
    setItems((current) => current.filter((item) => !kept(item) || !ids.includes(item.attachment.id)));
  }, []);

  return useMemo(
    () => ({
      items,
      attach,
      takeOff,
      markRefused,
      sent,
      /** The ids a message carries, in the order they were attached. */
      ids: items.filter(kept).map((item) => item.attachment.id),
      /** True while every attachment is kept by the server and none is on its way, so the message can go. */
      ready: items.every((item) => item.stage === "ready" && kept(item)),
      /** True when one never reached the server, so it has to be taken off before the message can go. */
      stuck: items.some((item) => item.stage === "failed" || (item.stage === "ready" && !kept(item))),
    }),
    [items, attach, takeOff, markRefused, sent],
  );
};

export type DraftAttachments = ReturnType<typeof useDraftAttachments>;

/** The attachments above the composer, each with its state and a way to take it off. */
export const DraftAttachmentList = ({ files, sessionId }: Readonly<{ files: DraftAttachments; sessionId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const status = useAttachmentStatus();
  if (files.items.length === 0) return null;
  /** What is happening to it, what went wrong, why it cannot go, or how it goes. */
  const draftStatus = (draft: DraftAttachment): string | null => {
    if (draft.stage === "uploading") return t("attachments.uploading");
    if (draft.stage === "removing") return t("attachments.removing");
    if (draft.error !== null) return draft.error;
    return draft.attachment === null ? null : status.of(draft.attachment);
  };
  return (
    <Group gap={6} mb={4} data-testid="chat-attachments">
      {files.items.map((draft) => {
        const attachment = draft.attachment;
        const said = draftStatus(draft);
        const problem = draft.error !== null || attachment?.refusal != null;
        return (
          <AttachmentChip
            key={draft.key}
            attachment={attachment ?? { id: "", kind: draft.kind, name: draft.name, mediaType: draft.mediaType, bytes: draft.bytes, record: draft.record }}
            sessionId={sessionId}
            status={said}
            problem={problem}
            working={draft.stage === "uploading" || draft.stage === "removing"}
            onRemove={() => void files.takeOff(draft)}
          />
        );
      })}
    </Group>
  );
};
