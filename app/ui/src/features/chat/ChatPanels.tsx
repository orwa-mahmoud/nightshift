import type { AssistantPlace, ChatPanelPlace, ChatPanelPlaces } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { useViewportSize } from "@mantine/hooks";
import { useSessions } from "@shared/chat/api";
import { type Chat, panelsThatFit } from "@shared/chat/open-chats";
import { useChatPanel } from "@shared/chat/panel";
import { usePhone } from "@shared/hooks/use-phone";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import classes from "./assistant.module.css";
import { ChatPanel } from "./ChatPanel";

interface Props {
  readonly button: AssistantPlace;
  readonly places: ChatPanelPlaces | undefined;
  readonly onPlace: (panel: number, place: ChatPanelPlace) => void;
}

/** What a conversation is called: its own title, or what a new one is for. */
const useChatName = (): ((chat: Chat) => string) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const sessions = useSessions().data?.sessions;
  return useCallback((chat) => sessions?.find((session) => session.id === chat.sessionId)?.title ?? t(`purpose.${chat.purpose}`), [sessions, t]);
};

/**
 * The open conversations, floating over whatever page is open: next to each other, each where the
 * person put it. A window too narrow for them shows the one in front, with the names of the others above it.
 */
export const ChatPanels = ({ button, places, onPlace }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const panel = useChatPanel();
  const nameOf = useChatName();
  const phone = usePhone();
  const room = useViewportSize();
  if (!panel.opened || room.width === 0) return null;
  const front = panel.chats.at(-1);
  const inOrder = [...panel.chats].sort((a, b) => a.slot - b.slot);
  const fit = Math.max(1, panelsThatFit(room.width));
  const isStacked = phone || inOrder.length > fit;
  /** One put away leaves its place in the row empty, so the others stand still, while the window has room for that. */
  const row = Math.max(...inOrder.map((chat) => chat.slot)) + 1;
  const hasGaps = row <= fit;
  const inRow = (chat: Chat, index: number) => {
    if (isStacked) return { slot: 0, count: 1 };
    return hasGaps ? { slot: chat.slot, count: row } : { slot: index, count: inOrder.length };
  };
  const names = isStacked && inOrder.length > 1 && (
    <Group gap={4} role="group" aria-label={t("openChats")} className={classes.names}>
      {inOrder.map((chat) => (
        <Button
          key={chat.key}
          size="compact-xs"
          variant={chat === front ? "light" : "subtle"}
          {...(chat === front ? {} : { color: "gray" })}
          aria-pressed={chat === front}
          className={classes.name}
          onClick={() => { panel.toFront(chat.key); }}
        >
          {nameOf(chat)}
        </Button>
      ))}
    </Group>
  );
  return (
    <div className={classes.panels}>
      {inOrder.map((chat, index) => {
        const place = isStacked ? 0 : chat.slot;
        return (
          <ChatPanel
            key={chat.key}
            chat={chat}
            name={nameOf(chat)}
            // One that is behind in a narrow window keeps going: it is only out of sight.
            hidden={isStacked && chat !== front}
            isFront={chat === front}
            layer={panel.chats.indexOf(chat)}
            names={names}
            phone={phone}
            stand={{
              button,
              kept: places?.[String(place + 1)],
              ...inRow(chat, index),
              room,
              onPlace: (to) => { onPlace(place + 1, to); },
            }}
          />
        );
      })}
    </div>
  );
};
