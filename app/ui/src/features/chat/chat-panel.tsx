import type { AssistantPlace } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { ActionIcon, FocusTrap, Group, Text, ThemeIcon, Tooltip } from "@mantine/core";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { IconArrowsMaximize, IconArrowsMinimize, IconListDetails, IconMapSearch, IconPlus, IconSparkles, IconX } from "@tabler/icons-react";
import { type KeyboardEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import type { ChatPlace } from "./chat-place";
import { ChatView } from "./ChatView";
import classes from "./assistant.module.css";
import { EDGE_ROOM, panelStyle } from "./assistant-place";
import { SESSIONS_PAGE_PATHS, sessionPath, sessionWindowPath } from "./paths";
import { GuidanceSearch } from "./guidance/GuidanceSearch";

/** The panel's width beside the button: comfortable for reading, never wider than the window allows. */
const PANEL_WIDTH = `min(420px, calc(100vw - ${String(EDGE_ROOM * 2)}px))`;

const WINDOW_FEATURES = "popup,width=480,height=760";

/** Opens a conversation in a window of its own, one window per conversation. */
export const openSessionWindow = (sessionId: string): void => {
  window.open(sessionWindowPath(sessionId), `nightshift-session-${sessionId}`, WINDOW_FEATURES);
};

/**
 * The assistant's panel, or a project session's, opened beside the assistant's button over whatever
 * page is open, or across the whole window: a header with the conversation's name and its actions,
 * then the conversation.
 */
export const ChatPanel = ({ place }: Readonly<{ place: AssistantPlace }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const panel = useChatPanel();
  const navigate = useNavigate();
  const [finding, setFinding] = useState(false);
  useReturnFocus(panel.opened);
  if (!panel.opened) return null;
  /** Escape closes the panel from anywhere inside it; a menu or list open on the control that has focus closes first. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Escape" || event.defaultPrevented || event.nativeEvent.isComposing) return;
    // A dialog or menu drawn from the panel sits outside it on the page, and handles its own Escape.
    if (!(event.target instanceof Element) || !event.currentTarget.contains(event.target)) return;
    if (event.target.getAttribute("aria-expanded") === "true") return;
    event.preventDefault();
    panel.close();
  };
  const move = (place: ChatPlace, sessionId: string) => {
    if (place === "page") void navigate(sessionPath(sessionId));
    if (place === "window") openSessionWindow(sessionId);
    if (place !== "panel") panel.close();
  };
  return (
    // Across the whole window the panel covers the page, so the focus stays inside it until it shrinks or closes.
    <FocusTrap active={panel.expanded}>
      <dialog
        open
        aria-modal={panel.expanded}
        aria-label={t("assistant")}
        className={classes.panel}
        data-expanded={panel.expanded}
        style={panel.expanded ? undefined : panelStyle(place, PANEL_WIDTH)}
        onKeyDown={onKeyDown}
        data-testid="chat-panel"
      >
        <header className={classes.header}>
          <Group gap="xs" wrap="nowrap">
            <ThemeIcon variant="light" radius="xl" size="md">
              <IconSparkles size={16} />
            </ThemeIcon>
            <Text fw={600}>{t("assistant")}</Text>
          </Group>
          <Group gap={4} wrap="nowrap">
            <Tooltip label={tDelegation("find.toggle")}>
              <ActionIcon variant="subtle" color="gray" aria-label={tDelegation("find.toggle")} aria-pressed={finding} onClick={() => { setFinding((open) => !open); }}>
                <IconMapSearch size={18} />
              </ActionIcon>
            </Tooltip>
            <Tooltip label={t("newAssistant")}>
              <ActionIcon variant="subtle" color="gray" aria-label={t("newAssistant")} onClick={() => { panel.open({ ...ASSISTANT }); }}>
                <IconPlus size={18} />
              </ActionIcon>
            </Tooltip>
            <Tooltip label={t("allSessions")}>
              <ActionIcon component={Link} to={SESSIONS_PAGE_PATHS.all} variant="subtle" color="gray" aria-label={t("allSessions")} onClick={panel.close}>
                <IconListDetails size={18} />
              </ActionIcon>
            </Tooltip>
            <Tooltip label={panel.expanded ? t("exitFullScreen") : t("fullScreen")}>
              <ActionIcon
                variant="subtle"
                color="gray"
                aria-label={panel.expanded ? t("exitFullScreen") : t("fullScreen")}
                aria-pressed={panel.expanded}
                // The trap that full screen starts leaves the focus on this button, where the person pressed.
                data-autofocus
                onClick={panel.toggleExpanded}
              >
                {panel.expanded ? <IconArrowsMinimize size={18} /> : <IconArrowsMaximize size={18} />}
              </ActionIcon>
            </Tooltip>
            <Tooltip label={t("closePanel")}>
              <ActionIcon variant="subtle" color="gray" aria-label={t("closePanel")} onClick={panel.close}>
                <IconX size={18} />
              </ActionIcon>
            </Tooltip>
          </Group>
        </header>
        {finding && <GuidanceSearch />}
        <div className={classes.body}>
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
      </dialog>
    </FocusTrap>
  );
};
