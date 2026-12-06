import type { ChatHost } from "../../contracts/chat.js";
import { ChatService } from "../application/chat/chat-service.js";
import type { ChatConnector, LaunchOptions, ProcessCallbacks, SessionStore, StoredSession } from "../application/chat/ports.js";
import { EventHub } from "../application/event-hub.js";
import { silentLogger } from "./area-services.js";

/** Sessions and transcripts kept in memory. */
export const memoryStore = () => {
  const sessions = new Map<string, StoredSession>();
  const transcripts = new Map<string, string>();
  const store: SessionStore = {
    list: () => Promise.resolve([...sessions.values()]),
    save: (session) => {
      sessions.set(session.summary.id, session);
      return Promise.resolve();
    },
    appendTranscript: (id, markdown) => {
      transcripts.set(id, (transcripts.get(id) ?? "") + markdown);
      return Promise.resolve();
    },
    readTranscript: (id) => Promise.resolve(transcripts.get(id)),
  };
  return { store, transcripts };
};

/** A connector that records each launch and lets the test drive the agent's side. */
export const fakeConnector = (host: ChatHost = "claude") => {
  const launches: { options: LaunchOptions; callbacks: ProcessCallbacks; sent: string[] }[] = [];
  const connector: ChatConnector = {
    host,
    launch(options, callbacks) {
      const launch = { options, callbacks, sent: [] as string[] };
      launches.push(launch);
      return { send: (text) => void launch.sent.push(text), stop: () => {
          callbacks.onExit(0, "");
          return Promise.resolve();
        } };
    },
  };
  return { connector, launches };
};


/** A chat service over the given connectors, its sessions in memory, its folders the ones named. */
export const chatServiceWith = (
  connectors: readonly ChatConnector[],
  options: { readonly events?: EventHub; readonly folders?: Readonly<Record<string, string>> } = {},
): ChatService =>
  new ChatService({
    connectors,
    store: memoryStore().store,
    events: options.events ?? new EventHub(),
    logger: silentLogger,
    now: () => new Date("2026-12-06T05:00:00Z"),
    folderFor: (projectId) => {
      if (projectId === null) return { path: "/home/ana", name: null };
      const path = options.folders?.[projectId];
      return path === undefined ? undefined : { path, name: projectId };
    },
    mcpUrlFor: (id) => `http://127.0.0.1:4848/api/mcp/sessions/${id}`,
    environmentFor: () => ({}),
    idleStopMs: 600_000,
    setTimer: () => () => undefined,
  });
