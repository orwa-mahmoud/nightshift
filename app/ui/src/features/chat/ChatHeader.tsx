import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Group, Text, Tooltip } from "@mantine/core";
import { IconExternalLink, IconLayoutSidebarRight, IconMaximize, IconPlayerStop } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { SESSION_STATE_COLORS } from "./session-state";
import type { ChatPlace } from "./chat-place";

/** The conversation's name and state, and the ways to move it to another place or stop it. */
export const ChatHeader = ({ session, sessionId, place, purpose, working, onMove, onStop }: Readonly<{
  session: ChatSessionSummary | null;
  sessionId: string | null;
  place: ChatPlace;
  purpose: SessionPurpose;
  working: boolean;
  onMove: ((place: ChatPlace, sessionId: string) => void) | undefined;
  onStop: (sessionId: string) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Group justify="space-between" gap="xs" wrap="nowrap">
      <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
        <Text fw={600} size="sm" truncate>
          {session?.title ?? t(`purpose.${purpose}`)}
        </Text>
        {session !== null && (
          <Badge size="xs" variant="light" color={SESSION_STATE_COLORS[session.state]}>
            {t(`state.${session.state}`)}
          </Badge>
        )}
        {session?.runId != null && (
          <Badge size="xs" variant="outline" color="gray" data-testid="chat-run">
            {t("run.bound", { run: session.runId })}
          </Badge>
        )}
      </Group>
      {sessionId !== null && (
        <Group gap={2} wrap="nowrap">
          {place !== "panel" && (
            <Tooltip label={t("actions.toPanel")}>
              <ActionIcon variant="subtle" aria-label={t("actions.toPanel")} onClick={() => onMove?.("panel", sessionId)}>
                <IconLayoutSidebarRight size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {place === "panel" && (
            <Tooltip label={t("actions.fullPage")}>
              <ActionIcon variant="subtle" aria-label={t("actions.fullPage")} onClick={() => onMove?.("page", sessionId)}>
                <IconMaximize size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {place !== "window" && (
            <Tooltip label={t("actions.popOut")}>
              <ActionIcon variant="subtle" aria-label={t("actions.popOut")} onClick={() => onMove?.("window", sessionId)}>
                <IconExternalLink size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {working && (
            <Tooltip label={t("actions.stop")}>
              <ActionIcon variant="subtle" color="red" aria-label={t("actions.stop")} onClick={() => { onStop(sessionId); }}>
                <IconPlayerStop size={16} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      )}
    </Group>
  );
};
