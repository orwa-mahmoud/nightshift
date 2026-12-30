import { NAMESPACES } from "@core/constants";
import { ActionIcon, FocusTrap, Group, Text, ThemeIcon, Tooltip } from "@mantine/core";
import { OffersActions } from "@shared/catalog/context";
import type { Chat } from "@shared/chat/open-chats";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { isComposing } from "@shared/hooks/composing";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { IconArrowsMaximize, IconArrowsMinimize, IconArrowsMove, IconChevronDown, IconListDetails, IconPlus, IconSparkles } from "@tabler/icons-react";
import { type CSSProperties, type KeyboardEvent, type ReactNode, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { panelStyle } from "./assistant-place";
import classes from "./assistant.module.css";
import type { ChatPlace } from "./chat-place";
import { openSessionWindow } from "./chat-window";
import { ChatView } from "./ChatView";
import { RIMS } from "./panel-place";
import { SESSIONS_PAGE_PATHS, sessionPath } from "./paths";
import { type PanelStand, usePanelBox } from "./use-panel-box";

interface Props {
  readonly chat: Chat;
  readonly name: string;
  readonly hidden: boolean;
  readonly isFront: boolean;
  /** How far in front it stands. */
  readonly layer: number;
  /** The names of the open conversations, where only one of them shows. */
  readonly names: ReactNode;
  /** On a phone it stands beside the button and takes the width there is. */
  readonly phone: boolean;
  readonly stand: PanelStand;
}

/** The width beside the button on a phone. */
const PHONE_WIDTH = "calc(100vw - 16px)";

/**
 * One conversation in a panel over the page, or across the whole window: a header with its actions,
 * by which the panel is moved, then the conversation. Its edges and corners change its size.
 */
export const ChatPanel = ({ chat, name, hidden, isFront, layer, names, phone, stand }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const panel = useChatPanel();
  const navigate = useNavigate();
  const { box, dragging, handlers, onArrow } = usePanelBox(stand);
  useReturnFocus(true);
  const isExpanded = panel.expanded === chat.key;
  const isLoose = !phone && !isExpanded;
  const collapse = () => { panel.collapse(chat.key); };
  /** Escape puts the panel away from anywhere inside it; a menu or list open on the control that has focus closes first. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Escape" || event.defaultPrevented || dragging || isComposing(event.nativeEvent)) return;
    // A dialog or menu drawn from the panel sits outside it on the page, and handles its own Escape.
    if (!(event.target instanceof Element) || !event.currentTarget.contains(event.target)) return;
    if (event.target.getAttribute("aria-expanded") === "true") return;
    event.preventDefault();
    collapse();
  };
  const move = (place: ChatPlace, sessionId: string) => {
    if (place === "page") void navigate(sessionPath(sessionId));
    if (place === "window") openSessionWindow(sessionId);
    if (place !== "panel") collapse();
  };
  const place = (): CSSProperties => {
    if (isExpanded) return {};
    return phone ? panelStyle(stand.button, PHONE_WIDTH) : box;
  };
  const toFront = () => { panel.toFront(chat.key); };
  return (
    // Across the whole window the panel covers the page, so the focus stays inside it until it shrinks or is put away.
    <FocusTrap active={isExpanded}>
      <dialog
        open
        aria-modal={isExpanded}
        aria-label={name}
        className={classes.panel}
        data-expanded={isExpanded}
        data-dragging={dragging}
        style={{ ...place(), zIndex: layer, ...(hidden ? { display: "none" } : {}) }}
        onKeyDown={onKeyDown}
        onPointerDownCapture={toFront}
        onFocusCapture={toFront}
        data-testid="chat-panel"
      >
        <div className={classes.frame}>
          <header className={classes.header} data-loose={isLoose} {...(isLoose ? handlers : {})}>
            <Group gap="xs" wrap="nowrap">
              <ThemeIcon variant="light" radius="xl" size="md">
                <IconSparkles size={16} />
              </ThemeIcon>
              <Text fw={600} truncate>{t("assistant")}</Text>
            </Group>
            <Group gap={4} wrap="nowrap">
              {isLoose && (
                <Tooltip label={t("movePanel")} multiline maw={260}>
                  <ActionIcon variant="subtle" color="gray" aria-label={t("movePanel")} onKeyDown={onArrow}>
                    <IconArrowsMove size={18} />
                  </ActionIcon>
                </Tooltip>
              )}
              <Tooltip label={t("newAssistant")}>
                <ActionIcon variant="subtle" color="gray" aria-label={t("newAssistant")} onClick={() => { panel.open({ ...ASSISTANT }); }}>
                  <IconPlus size={18} />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={t("allSessions")}>
                <ActionIcon component={Link} to={SESSIONS_PAGE_PATHS.all} variant="subtle" color="gray" aria-label={t("allSessions")} onClick={collapse}>
                  <IconListDetails size={18} />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={isExpanded ? t("exitFullScreen") : t("fullScreen")}>
                <ActionIcon
                  variant="subtle"
                  color="gray"
                  aria-label={isExpanded ? t("exitFullScreen") : t("fullScreen")}
                  aria-pressed={isExpanded}
                  // The trap that full screen starts leaves the focus on this button, where the person pressed.
                  data-autofocus
                  onClick={() => { panel.toggleExpanded(chat.key); }}
                >
                  {isExpanded ? <IconArrowsMinimize size={18} /> : <IconArrowsMaximize size={18} />}
                </ActionIcon>
              </Tooltip>
              <Tooltip label={t("collapsePanel")}>
                <ActionIcon variant="subtle" color="gray" aria-label={t("collapsePanel")} onClick={collapse}>
                  <IconChevronDown size={18} />
                </ActionIcon>
              </Tooltip>
            </Group>
          </header>
          {names}
          <div className={classes.body}>
            {/* The conversation loads its words when it first opens: until then the panel waits, not the page behind it. */}
            <Suspense fallback={null}>
              {/* An agent acts on the open conversation: the one in front. */}
              <OffersActions value={isFront}>
                <ChatView
                  sessionId={chat.sessionId}
                  place="panel"
                  purpose={chat.purpose}
                  {...(chat.projectId === undefined ? {} : { projectId: chat.projectId })}
                  onStarted={(sessionId) => { panel.show(chat.key, sessionId); }}
                  onMove={move}
                />
              </OffersActions>
            </Suspense>
          </div>
        </div>
        {isLoose && RIMS.map(({ x, y }) => <div key={`${String(x)} ${String(y)}`} aria-hidden className={classes.rim} data-x={x} data-y={y} {...handlers} />)}
      </dialog>
    </FocusTrap>
  );
};
