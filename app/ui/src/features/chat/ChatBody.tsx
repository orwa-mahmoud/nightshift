import type { ChatSessionSummary, PendingAsk, SessionPurpose, TranscriptEntry } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Loader, ScrollArea, Stack, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { isNotThere } from "@shared/api/client";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { Suspense } from "react";
import { useTranslation } from "react-i18next";
import { ApprovalCard } from "@shared/approval/ApprovalCard";
import type { useAsksOf } from "@shared/approval/asks";
import { Thread, type ThreadActions } from "./Thread";
import { type ThreadItem } from "./chat-thread";
import type { BlockContext } from "@shared/markdown/Blocks";
import type { useLiveSession } from "./use-live-session";
import { readKeyOf } from "./voice/ReadAloud";
import { AskCard, Entry } from "./ChatEntry";
import { PlanCard } from "./PlanCard";
import type { useFollowEnd } from "./use-follow-end";
import { IconArrowDown } from "@tabler/icons-react";
import classes from "./chat.module.css";

/** Something under way, in words beside a turning mark. */
const Waiting = ({ children }: Readonly<{ children: string }>) => (
  <Group gap="xs">
    <Loader size="xs" />
    <Text size="xs" c="dimmed">
      {children}
    </Text>
  </Group>
);

/** The way to the end of a conversation read further up; it stands out while the agent waits for the person. */
const ToEnd = ({ isWaitedFor, onClick }: Readonly<{ isWaitedFor: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  return (
    <Button size="compact-sm" radius="xl" variant={isWaitedFor ? "filled" : "default"} className={classes.toEnd} leftSection={<IconArrowDown size={14} aria-hidden />} onClick={onClick} data-testid="chat-to-end">
      {isWaitedFor ? tApproval("notice.mark") : t("thread.toEnd")}
    </Button>
  );
};

interface TurnsProps {
  readonly session: ChatSessionSummary | null;
  readonly sessionId: string | null;
  /** What its events hold; null for a conversation from before they were kept, which is drawn from its transcript. */
  readonly thread: readonly ThreadItem[] | null;
  readonly transcript: readonly { readonly key: string; readonly item: TranscriptEntry }[];
  readonly showTools: boolean;
  readonly links: BlockContext;
  readonly actions: ThreadActions;
}

type LiveDetail = ReturnType<typeof useLiveSession>["detail"];

/** Whether the app keeps no such conversation, or none any more: one on screen may be deleted in another window. */
export const isKeptNoMore = ({ error }: LiveDetail): boolean => isNotThere(error);

/** Whether the conversation's link leads to none the app keeps. */
export const leadsNowhere = (detail: LiveDetail): boolean => detail.data === undefined && isKeptNoMore(detail);

/** What stands in the thread's place until the conversation is read. */
const Unread = ({ detail }: Readonly<{ detail: LiveDetail }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  if (leadsNowhere(detail)) return <StateView state={{ kind: "empty", message: t("gone") }} />;
  return (
    <QueryState isPending={detail.isPending} error={detail.error} hasData={false} onRetry={() => void detail.refetch()} skeleton={<Waiting>{tCommon("states.loading")}</Waiting>}>
      {null}
    </QueryState>
  );
};

/** The turns of a conversation. */
const Turns = ({ session, sessionId, thread, transcript, showTools, links, actions }: Readonly<TurnsProps>) => {
  const host = session?.host ?? "";
  if (thread === null) {
    return transcript.map(({ key, item }) => <Entry key={key} entry={item} host={host} {...(sessionId === null ? {} : { readKey: readKeyOf(sessionId, key) })} />);
  }
  return (
    <Thread
      key={sessionId}
      items={thread}
      sessionId={sessionId}
      host={host}
      connection={session?.connection ?? null}
      showTools={showTools}
      links={links}
      {...actions}
      {...(sessionId === null ? {} : { readKeyOf: (key: string) => readKeyOf(sessionId, key) })}
    />
  );
};

interface ChatBodyProps {
  readonly turns: TurnsProps;
  readonly detail: LiveDetail;
  readonly purpose: SessionPurpose;
  /** What an agent asks the person: about its own tools, and before it changes a record. */
  readonly pending: readonly PendingAsk[];
  readonly asks: ReturnType<typeof useAsksOf>;
  /** Whether the agent works and nothing of its reply shows yet. */
  readonly isSilent: boolean;
  readonly follow: ReturnType<typeof useFollowEnd>;
}

/** The part of a conversation that scrolls: its turns, and under them what its agent waits on. */
export const ChatBody = ({ turns, detail, purpose, pending, asks, isSilent, follow }: ChatBodyProps) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agentTitle = useAgentTitle();
  const { session, sessionId } = turns;
  /** Nothing is left to read, as for a conversation not started yet. */
  const isRead = sessionId === null || detail.data !== undefined;
  const isEmpty = (turns.thread ?? turns.transcript).length === 0;
  const waits = pending.length + asks.length;
  const agent = agentTitle(session?.host ?? "");
  return (
    <div className={classes.scroll}>
      <ScrollArea h="100%" type="auto" offsetScrollbars="present" viewportRef={follow.viewport} onScrollPositionChange={follow.onScroll}>
        <Stack gap="md" className={classes.column} py="xs" ref={follow.content}>
          {!isRead && <Unread detail={detail} />}
          {isRead && isEmpty && (
            <Text size="sm" c="dimmed">
              {t(`empty.${purpose}`)}
            </Text>
          )}
          <Turns {...turns} />
          {sessionId !== null && pending.map((ask) =>
            ask.plan === null ? <AskCard key={ask.requestId} sessionId={sessionId} ask={ask} agent={agent} /> : <PlanCard key={ask.requestId} sessionId={sessionId} requestId={ask.requestId} plan={ask.plan} agent={agent} links={turns.links} />,
          )}
          {/* A card loads the words of what it is about, and the rest of the conversation stays in place meanwhile. */}
          <Suspense fallback={null}>
            {asks.map((ask) => <ApprovalCard key={ask.callId} ask={ask} agent={agent} />)}
          </Suspense>
          {isSilent && waits === 0 && <Waiting>{t("working")}</Waiting>}
        </Stack>
      </ScrollArea>
      {follow.away && <ToEnd isWaitedFor={waits > 0} onClick={follow.toEnd} />}
    </div>
  );
};
