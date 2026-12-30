import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { ASSISTANT, type Chat, mostOpen, NONE_OPEN, type OpenChats, putAway, reopened, type Target, withCollapsed, withFront, without, withOpened, withSession } from "./open-chats";

export { ASSISTANT } from "./open-chats";

/** The channel a conversation's own window uses to hand it back to the main window's panel. */
const CHANNEL = "nightshift-chat";
/** What this tab has open, kept across a load of the page. */
const KEPT = "nightshift.open-chats";

interface PanelContext {
  /** Whether the open conversations show, or are put away. */
  readonly opened: boolean;
  /** The conversations open in a panel, the one in front last. */
  readonly chats: readonly Chat[];
  /** The key of the panel that fills the window, if any. */
  readonly expanded: string | null;
  /** Opens a conversation beside the ones that show; with nothing named, brings back the ones put away. */
  readonly open: (target?: Partial<Target>) => void;
  /** Puts one panel away; its conversation goes on. */
  readonly collapse: (key: string) => void;
  /** Puts all of them away, or brings them back. */
  readonly toggle: () => void;
  readonly toggleExpanded: (key: string) => void;
  /** Brings a panel that fills the window back to its place. */
  readonly shrink: () => void;
  readonly toFront: (key: string) => void;
  /** The conversation a panel began, or carried on in: the panel stays with it, showing or put away. */
  readonly show: (key: string, sessionId: string) => void;
  /** Closes the panel of a conversation that is gone for good. */
  readonly drop: (sessionId: string) => void;
}

const Context = createContext<PanelContext | null>(null);

/** Asks the main window to show a conversation in its panel; its own window then closes. */
export const handBackToPanel = (sessionId: string): void => {
  const channel = new BroadcastChannel(CHANNEL);
  channel.postMessage({ sessionId });
  channel.close();
};

const kept = (): OpenChats => {
  const text = sessionStorage.getItem(KEPT);
  return text === null ? NONE_OPEN : (JSON.parse(text) as OpenChats);
};

/** Which conversations are open in panels, for the whole screen. */
export const ChatPanelProvider = ({ children }: Readonly<{ children: ReactNode }>) => {
  const [now, setNow] = useState(kept);
  useEffect(() => { sessionStorage.setItem(KEPT, JSON.stringify(now)); }, [now]);
  const open = useCallback(
    (next: Partial<Target> = {}) => {
      const isReopen = next.sessionId === undefined && next.purpose === undefined;
      const most = mostOpen(window.innerWidth);
      setNow((current) => (isReopen ? reopened(current) : withOpened(current, { ...ASSISTANT, ...next }, most)));
    },
    [],
  );
  useEffect(() => {
    const channel = new BroadcastChannel(CHANNEL);
    channel.onmessage = (message: MessageEvent<{ sessionId?: unknown }>) => {
      if (typeof message.data.sessionId === "string") open({ sessionId: message.data.sessionId });
    };
    return () => { channel.close(); };
  }, [open]);
  const actions = useMemo(
    () => ({
      open,
      collapse: (key: string) => { setNow((current) => withCollapsed(current, key)); },
      toggle: () => { setNow((current) => (current.opened ? putAway(current) : reopened(current))); },
      toggleExpanded: (key: string) => { setNow((current) => ({ ...withFront(current, key), expanded: current.expanded === key ? null : key })); },
      shrink: () => { setNow((current) => ({ ...current, expanded: null })); },
      toFront: (key: string) => { setNow((current) => withFront(current, key)); },
      show: (key: string, sessionId: string) => { setNow((current) => withSession(current, key, sessionId)); },
      drop: (sessionId: string) => { setNow((current) => without(current, sessionId)); },
    }),
    [open],
  );
  const value = useMemo<PanelContext>(() => ({ opened: now.opened, chats: now.chats, expanded: now.expanded, ...actions }), [now, actions]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
};

export const useChatPanel = (): PanelContext => {
  const value = useContext(Context);
  if (value === null) throw new Error("useChatPanel needs a ChatPanelProvider above it");
  return value;
};
