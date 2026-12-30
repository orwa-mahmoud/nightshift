import type { ActionCall, HeldCall } from "./catalog.js";
import type { ChatEvent, ChatSessionSummary } from "./chat.js";
import type { AuthorityAnswer, OnBehalf } from "./delegation.js";
import type { TimelineEvent } from "./timeline.js";

/** Server-sent events the app streams to the screen. */
export const EVENT_TYPES = {
  projectsChanged: "projects-changed",
  recordsChanged: "records-changed",
  chat: "chat",
  /** The app's copy of a conversation was deleted. */
  chatDeleted: "chat-deleted",
  catalogCall: "catalog-call",
  /** The person is asked about a change an agent wants to make, or is no longer. */
  catalogAsks: "catalog-asks",
  /** The person answered: the screen that runs calls carries it out. */
  catalogAnswer: "catalog-answer",
  timeline: "timeline",
  schedulesChanged: "schedules-changed",
  /** A character, a choice of one or a skill library changed, in the app or by `ns character`. Screens read them again. */
  charactersChanged: "characters-changed",
  /** A planning council changed: an answer, an edit, a decision or a participant. Screens read it again. */
  councilChanged: "council-changed",
  /** A plan's proposal board changed: a change, an answer or a dispatch. Screens read it again. */
  boardChanged: "board-changed",
} as const;

export type AppEvent =
  | { readonly type: typeof EVENT_TYPES.projectsChanged; readonly at: string }
  /** The server read the schedules again, after a change in a project's or the person's schedule records. */
  | { readonly type: typeof EVENT_TYPES.schedulesChanged; readonly at: string }
  | { readonly type: typeof EVENT_TYPES.charactersChanged; readonly at: string }
  | { readonly type: typeof EVENT_TYPES.chatDeleted; readonly sessionId: string; readonly at: string }
  | { readonly type: typeof EVENT_TYPES.councilChanged; readonly councilId: string; readonly projectId: string; readonly at: string }
  | { readonly type: typeof EVENT_TYPES.boardChanged; readonly projectId: string; readonly planKey: string; readonly at: string }
  | {
      readonly type: typeof EVENT_TYPES.recordsChanged;
      readonly projectId: string;
      readonly paths: readonly string[];
      /** Whether the change is only what a shift at work writes as it goes: its usage, its log, how long ago it moved. A core before this says nothing. */
      readonly progress?: boolean;
      readonly at: string;
    }
  | {
      readonly type: typeof EVENT_TYPES.chat;
      readonly sessionId: string;
      readonly session: ChatSessionSummary;
      readonly event: ChatEvent;
      /** The event's number in its conversation and its turn; null for a state, which is where the session stands and no part of what was said. */
      readonly seq: number | null;
      readonly turn: number | null;
      readonly at: string;
    }
  /** The server asks the open screen to run a catalog call for an agent and report its receipt. */
  | {
      readonly type: typeof EVENT_TYPES.catalogCall;
      readonly callId: string;
      /** Only this screen runs the call, so a second open tab never runs it twice. */
      readonly screenId: string;
      readonly call: ActionCall;
      /** The session whose agent made the call; absent for an agent outside the app. */
      readonly by?: { readonly sessionId: string; readonly title: string };
      /** Who stands behind a session's call; absent for an agent outside the app. */
      readonly onBehalf?: OnBehalf;
      /** What the delegations decided when the server forwarded the call. */
      readonly authority?: AuthorityAnswer;
      readonly at: string;
    }
  | { readonly type: typeof EVENT_TYPES.catalogAsks; readonly at: string }
  | { readonly type: typeof EVENT_TYPES.catalogAnswer; readonly screenId: string; readonly held: HeldCall; readonly approved: boolean; readonly at: string }
  /** One new moment on a shift's timeline. The snapshot route has the ones already recorded. */
  | {
      readonly type: typeof EVENT_TYPES.timeline;
      readonly projectId: string;
      readonly shiftId: string;
      readonly event: TimelineEvent;
      readonly at: string;
    };
