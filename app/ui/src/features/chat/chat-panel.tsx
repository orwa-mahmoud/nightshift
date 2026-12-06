import { NAMESPACES } from "@core/constants";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { ActionIcon, Anchor, Group, Paper, Tooltip } from "@mantine/core";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { type ChatPlace, ChatView } from "./ChatView";
import { SESSIONS_PAGE_PATHS, sessionPath, sessionWindowPath } from "./paths";

const WINDOW_FEATURES = "popup,width=480,height=760";

/** Opens a conversation in a window of its own, one window per conversation. */
export const openSessionWindow = (sessionId: string): void => {
  window.open(sessionWindowPath(sessionId), `nightshift-session-${sessionId}`, WINDOW_FEATURES);
};

/** The dock's panel: the assistant, or a project session, beside whatever page is open. */
export const ChatPanel = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const panel = useChatPanel();
  const navigate = useNavigate();
  if (!panel.opened) return null;
  const move = (place: ChatPlace, sessionId: string) => {
    if (place === "page") void navigate(sessionPath(sessionId));
    if (place === "window") openSessionWindow(sessionId);
    if (place !== "panel") panel.close();
  };
  return (
    <Paper
      component="aside"
      aria-label={t("assistant")}
      className={surfaces.solid}
      p="sm"
      radius="lg"
      style={{ position: "fixed", insetInlineEnd: 16, top: 16, bottom: 96, width: "min(420px, calc(100vw - 32px))", zIndex: "var(--layer-chat-panel)", display: "flex", flexDirection: "column", gap: 8 }}
      data-testid="chat-panel"
    >
      <Group justify="space-between">
        <Group gap="sm">
          <Anchor component="button" type="button" size="xs" onClick={() => { panel.open({ ...ASSISTANT }); }}>
            {t("newAssistant")}
          </Anchor>
          <Anchor component={Link} to={SESSIONS_PAGE_PATHS.all} size="xs" onClick={panel.close}>
            {t("allSessions")}
          </Anchor>
        </Group>
        <Tooltip label={t("closePanel")}>
          <ActionIcon variant="subtle" aria-label={t("closePanel")} onClick={panel.close}>
            <IconX size={16} />
          </ActionIcon>
        </Tooltip>
      </Group>
      <div style={{ flex: 1, minHeight: 0 }}>
        <ChatView
          key={panel.target.key}
          sessionId={panel.target.sessionId}
          place="panel"
          purpose={panel.target.purpose}
          {...(panel.target.projectId === undefined ? {} : { projectId: panel.target.projectId })}
          onStarted={panel.show}
          onMove={move}
        />
      </div>
    </Paper>
  );
};
