import type { SessionPurpose } from "@contracts/chat";
import { SESSION_PURPOSES } from "@contracts/chat";
import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

/** The channel a conversation's own window uses to hand it back to the main window's panel. */
const CHANNEL = "nightshift-chat";

export interface Target {
  /** Changes only when the panel opens something else, so a conversation that starts keeps its view. */
  readonly key: string;
  readonly sessionId: string | null;
  readonly purpose: SessionPurpose;
  readonly projectId?: string;
}

export interface PanelContext {
  readonly opened: boolean;
  /** The panel fills the window instead of opening beside its button. */
  readonly expanded: boolean;
  readonly target: Target;
  readonly open: (target?: Partial<Omit<Target, "key">>) => void;
  readonly close: () => void;
  readonly toggle: () => void;
  readonly toggleExpanded: () => void;
  /** The conversation a target began, or carried on in: the panel stays with it, open or closed, unless it holds another target since. */
  readonly show: (key: string, sessionId: string) => void;
}

const Context = createContext<PanelContext | null>(null);
/** A new conversation with the assistant. */
export const ASSISTANT = { sessionId: null, purpose: SESSION_PURPOSES.assistant } as const;

/** Asks the main window to show a conversation in its panel; its own window then closes. */
export const handBackToPanel = (sessionId: string): void => {
  const channel = new BroadcastChannel(CHANNEL);
  channel.postMessage({ sessionId });
  channel.close();
};

/** Which conversation the dock's panel shows, and whether it is open, for the whole screen. */
export const ChatPanelProvider = ({ children }: Readonly<{ children: ReactNode }>) => {
  const [opened, setOpened] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [target, setTarget] = useState<Target>({ ...ASSISTANT, key: "assistant" });
  const opening = useRef(0);
  const open = useCallback((next: Partial<Omit<Target, "key">> = {}) => {
    const reopen = next.sessionId === undefined && next.purpose === undefined;
    opening.current += 1;
    const key = next.sessionId ?? `new-${String(opening.current)}`;
    setTarget((current) => (reopen ? current : { ...ASSISTANT, ...next, key }));
    setOpened(true);
  }, []);
  useEffect(() => {
    const channel = new BroadcastChannel(CHANNEL);
    channel.onmessage = (message: MessageEvent<{ sessionId?: unknown }>) => {
      if (typeof message.data.sessionId === "string") open({ sessionId: message.data.sessionId });
    };
    return () => { channel.close(); };
  }, [open]);
  const value = useMemo<PanelContext>(
    () => ({
      opened,
      expanded,
      target,
      open,
      close: () => {
        setOpened(false);
        setExpanded(false);
      },
      toggle: () => {
        setOpened((current) => !current);
        setExpanded(false);
      },
      toggleExpanded: () => { setExpanded((current) => !current); },
      show: (key, sessionId) => { setTarget((current) => (current.key === key ? { ...current, sessionId } : current)); },
    }),
    [opened, expanded, target, open],
  );
  return <Context.Provider value={value}>{children}</Context.Provider>;
};

export const useChatPanel = (): PanelContext => {
  const value = useContext(Context);
  if (value === null) throw new Error("useChatPanel needs a ChatPanelProvider above it");
  return value;
};
