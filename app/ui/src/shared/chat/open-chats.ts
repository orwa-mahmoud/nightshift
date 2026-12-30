import type { SessionPurpose } from "@contracts/chat";
import { SESSION_PURPOSES } from "@contracts/chat";
import { CHAT_PANEL_SIZE, CHAT_PANELS_MAX } from "@contracts/settings";
import { LAYOUT } from "@core/constants";

/** What to open: a conversation, or with none a new one for a purpose and a project. */
export interface Target {
  readonly sessionId: string | null;
  readonly purpose: SessionPurpose;
  readonly projectId?: string;
}

/** A conversation open in a panel of its own. */
export interface Chat extends Target {
  /** Stays the same while the panel is open, so a conversation that starts keeps its view. */
  readonly key: string;
  /** Which of the panels it stands in, from 0: each has a place of its own. */
  readonly slot: number;
}

export interface OpenChats {
  /** Whether they show; put away together, they wait for the assistant's button. */
  readonly opened: boolean;
  /** The one in front is last. */
  readonly chats: readonly Chat[];
  /** The key of the one that fills the window, if any. */
  readonly expanded: string | null;
  /** How many were opened, which gives each its own key. */
  readonly count: number;
}

/** A new conversation with the assistant. */
export const ASSISTANT: Target = { sessionId: null, purpose: SESSION_PURPOSES.assistant };
export const NONE_OPEN: OpenChats = { opened: false, chats: [], expanded: null, count: 0 };

/** How many panels of the smallest size fit next to each other in a window so wide. */
export const panelsThatFit = (width: number): number =>
  Math.floor((width - 2 * LAYOUT.floatEdgePx + LAYOUT.floatGapPx) / (CHAT_PANEL_SIZE.minWidth + LAYOUT.floatGapPx));

/** How many can be open in a window so wide. */
export const mostOpen = (width: number): number => Math.min(CHAT_PANELS_MAX, Math.max(LAYOUT.chatPanelsAlways, panelsThatFit(width)));

const inFront = (chats: readonly Chat[], front: Chat): readonly Chat[] => [...chats.filter((chat) => chat.key !== front.key), front];

const freeSlot = (chats: readonly Chat[], slot = 0): number => (chats.some((chat) => chat.slot === slot) ? freeSlot(chats, slot + 1) : slot);

/** Whether a chat is what `target` asks for: the same conversation, or a new one not started yet for the same purpose. */
const isSame = (chat: Chat, target: Target): boolean =>
  target.sessionId === null ? chat.sessionId === null && chat.purpose === target.purpose && chat.projectId === target.projectId : chat.sessionId === target.sessionId;

/**
 * `target` opened beside the conversations that show; one that is open already comes to the front.
 * With `most` of them open, the one left alone the longest makes room.
 */
export const withOpened = (now: OpenChats, target: Target, most: number): OpenChats => {
  const same = now.chats.find((chat) => isSame(chat, target));
  const expandedAs = (key: string): string | null => (now.expanded === null ? null : key);
  if (same !== undefined) return { ...now, opened: true, chats: inFront(now.chats, same), expanded: expandedAs(same.key) };
  // The ones put away stay away: only what was asked for comes up.
  const beside = now.opened ? now.chats.slice(Math.max(0, now.chats.length - most + 1)) : [];
  const count = now.count + 1;
  const chat: Chat = { ...target, key: String(count), slot: freeSlot(beside) };
  return { opened: true, chats: [...beside, chat], expanded: expandedAs(chat.key), count };
};

/** The conversations put away last, or a new one with the assistant when there are none. */
export const reopened = (now: OpenChats): OpenChats => (now.chats.length === 0 ? withOpened(now, ASSISTANT, 1) : { ...now, opened: true });

export const putAway = (now: OpenChats): OpenChats => ({ ...now, opened: false, expanded: null });

/** One panel put away. The last one is what the assistant's button brings back. */
export const withCollapsed = (now: OpenChats, key: string): OpenChats => {
  const rest = now.chats.filter((chat) => chat.key !== key);
  if (rest.length === 0) return putAway(now);
  return { ...now, chats: rest, expanded: now.expanded === key ? null : now.expanded };
};

/** Without a conversation that is gone for good. */
export const without = (now: OpenChats, sessionId: string): OpenChats => {
  const chats = now.chats.filter((chat) => chat.sessionId !== sessionId);
  if (chats.length === now.chats.length) return now;
  return { ...now, chats, opened: now.opened && chats.length > 0, expanded: chats.some((chat) => chat.key === now.expanded) ? now.expanded : null };
};

export const withFront = (now: OpenChats, key: string): OpenChats => {
  const chat = now.chats.find((each) => each.key === key);
  return chat === undefined || now.chats.at(-1) === chat ? now : { ...now, chats: inFront(now.chats, chat) };
};

/** The conversation a panel began, or carried on in: the panel stays with it, open or put away, and no other panel shows it too. */
export const withSession = (now: OpenChats, key: string, sessionId: string): OpenChats =>
  now.chats.some((chat) => chat.key === key)
    ? { ...now, chats: now.chats.filter((chat) => chat.key === key || chat.sessionId !== sessionId).map((chat) => (chat.key === key ? { ...chat, sessionId } : chat)) }
    : now;
