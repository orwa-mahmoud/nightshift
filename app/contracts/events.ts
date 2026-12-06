import type { ActionCall } from "./catalog.js";
import type { ChatEvent, ChatSessionSummary } from "./chat.js";

/** Server-sent events the app streams to the screen. */
export const EVENT_TYPES = {
  projectsChanged: "projects-changed",
  recordsChanged: "records-changed",
  chat: "chat",
  catalogCall: "catalog-call",
} as const;

export type AppEvent =
  | { readonly type: typeof EVENT_TYPES.projectsChanged; readonly at: string }
  | {
      readonly type: typeof EVENT_TYPES.recordsChanged;
      readonly projectId: string;
      readonly paths: readonly string[];
      readonly at: string;
    }
  | {
      readonly type: typeof EVENT_TYPES.chat;
      readonly sessionId: string;
      readonly session: ChatSessionSummary;
      readonly event: ChatEvent;
      readonly at: string;
    }
  /** The server asks the open screen to run a catalog call for an agent and report its receipt. */
  | {
      readonly type: typeof EVENT_TYPES.catalogCall;
      readonly callId: string;
      /** Only this screen runs the call, so a second open tab never runs it twice. */
      readonly screenId: string;
      readonly call: ActionCall;
      readonly at: string;
    };
