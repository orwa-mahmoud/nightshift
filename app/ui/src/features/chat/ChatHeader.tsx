import { type ChatSessionSummary, SESSION_PURPOSES, type SessionPurpose } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder, leftToRight } from "@core/direction";
import { ActionIcon, Badge, Group, Text, Tooltip } from "@mantine/core";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { IconExternalLink, IconLayoutSidebarRight, IconMaximize } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import type { ReactNode } from "react";
import { WAITS_COLOR } from "@shared/approval/asks";
import { SESSION_STATE_COLORS } from "./session-state";
import type { ChatPlace } from "./chat-place";
import { FindingsButton } from "@shared/told/FindingsDialog";
import { ToldButton } from "@shared/told/ToldButton";
import { plainWords } from "@shared/markdown/parse";

/** The conversation's name, that its agent is at work or waits for the person, and the ways to move it to another place. */
export const ChatHeader = ({ session, sessionId, place, purpose, working, waits, onMove, options }: Readonly<{
  session: ChatSessionSummary | null;
  sessionId: string | null;
  place: ChatPlace;
  purpose: SessionPurpose;
  working: boolean;
  /** Whether its agent waits for the person. */
  waits: boolean;
  onMove: ((place: ChatPlace, sessionId: string) => void) | undefined;
  /** The conversation's options, before the ways to move it. */
  options?: ReactNode;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  const shiftId = session?.shiftId ?? null;
  const shifts = useProjectShifts(shiftId === null ? null : (session?.projectId ?? null));
  /** The shift it is about by its title, and by its id until that is known. */
  const shiftName = (id: string): string => {
    const title = (shifts.data?.shifts ?? []).find((shift) => shift.id === id)?.title ?? "";
    return title === "" ? leftToRight(id) : inOwnOrder(plainWords(title));
  };
  return (
    <Group justify="space-between" gap="xs" wrap="nowrap">
      <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
        <Text fw={600} size="sm" truncate dir="auto">
          {session?.title ?? t(`purpose.${purpose}`)}
        </Text>
        {session !== null && (waits || working) && (
          <Badge size="xs" variant={waits ? "filled" : "light"} color={waits ? WAITS_COLOR : SESSION_STATE_COLORS[session.state]} style={{ flex: "none" }}>
            {waits ? tApproval("notice.mark") : t(`state.${session.state}`)}
          </Badge>
        )}
        {shiftId !== null && (
          <Badge size="xs" variant="outline" color="gray" tt="none" maw={200} data-testid="chat-shift">
            {t("shift.bound", { shift: shiftName(shiftId) })}
          </Badge>
        )}
      </Group>
      {sessionId !== null && (
        <Group gap={2} wrap="nowrap">
          {session?.purpose === SESSION_PURPOSES.audit ? <FindingsButton sessionId={sessionId} /> : <ToldButton of={{ sessionId }} compact />}
          {options}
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
        </Group>
      )}
    </Group>
  );
};
