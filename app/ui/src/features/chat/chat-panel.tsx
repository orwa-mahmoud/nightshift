import type { SessionPurpose } from "@contracts/chat";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Group, Paper, Tooltip } from "@mantine/core";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconX } from "@tabler/icons-react";
import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { type ChatPlace, ChatView } from "./ChatView";
import { SESSIONS_PAGE_PATHS, sessionPath, sessionWindowPath } from "./paths";

/** The channel a conversation's own window uses to hand it back to the main window's panel. */
const CHANNEL = "nightshift-chat";
const WINDOW_FEATURES = "popup,width=480,height=760";

interface Target {
  /** Changes only when the panel opens something else, so a conversation that starts keeps its view. */
  readonly key: string;
  readonly sessionId: string | null;
  readonly purpose: SessionPurpose;
  readonly projectId?: string;
}

interface PanelContext {
  readonly opened: boolean;
  readonly target: Target;
  open(target?: Partial<Omit<Target, "key">>): void;
  close(): void;
  toggle(): void;
  show(sessionId: string): void;
}

const Context = createContext<PanelContext | null>(null);
const ASSISTANT = { sessionId: null, purpose: SESSION_PURPOSES.assistant } as const;

/** Opens a conversation in a window of its own, one window per conversation. */
export const openSessionWindow = (sessionId: string): void => {
  window.open(sessionWindowPath(sessionId), `nightshift-session-${sessionId}`, WINDOW_FEATURES);
};

/** Asks the main window to show a conversation in its panel; its own window then closes. */
export const handBackToPanel = (sessionId: string): void => {
  const channel = new BroadcastChannel(CHANNEL);
  channel.postMessage({ sessionId });
  channel.close();
};

/** Which conversation the dock's panel shows, and whether it is open, for the whole screen. */
export const ChatPanelProvider = ({ children }: Readonly<{ children: ReactNode }>) => {
  const [opened, setOpened] = useState(false);
  const [target, setTarget] = useState<Target>({ ...ASSISTANT, key: "assistant" });
  const opening = useRef(0);
  const open = useCallback((next: Partial<Omit<Target, "key">> = {}) => {
    const reopen = next.sessionId === undefined && next.purpose === undefined;
    opening.current += 1;
    const key = next.sessionId ?? `new-${opening.current}`;
    setTarget((current) => (reopen ? current : { ...ASSISTANT, ...next, key }));
    setOpened(true);
  }, []);
  useEffect(() => {
    const channel = new BroadcastChannel(CHANNEL);
    channel.onmessage = (message: MessageEvent<{ sessionId?: unknown }>) => {
      if (typeof message.data.sessionId === "string") open({ sessionId: message.data.sessionId });
    };
    return () => channel.close();
  }, [open]);
  const value = useMemo<PanelContext>(
    () => ({
      opened,
      target,
      open,
      close: () => setOpened(false),
      toggle: () => setOpened((current) => !current),
      show: (sessionId) => setTarget((current) => ({ ...current, sessionId })),
    }),
    [opened, target, open],
  );
  return <Context.Provider value={value}>{children}</Context.Provider>;
};

export const useChatPanel = (): PanelContext => {
  const value = useContext(Context);
  if (value === null) throw new Error("useChatPanel needs a ChatPanelProvider above it");
  return value;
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
      style={{ position: "fixed", insetInlineEnd: 16, top: 16, bottom: 96, width: "min(420px, calc(100vw - 32px))", zIndex: 150, display: "flex", flexDirection: "column", gap: 8 }}
      data-testid="chat-panel"
    >
      <Group justify="space-between">
        <Group gap="sm">
          <Anchor component="button" type="button" size="xs" onClick={() => panel.open({ ...ASSISTANT })}>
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
