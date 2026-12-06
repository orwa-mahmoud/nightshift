import type { FastifyInstance } from "fastify";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../../../../contracts/api.js";
import { CHAT_PATHS, type ChatSessionSummary } from "../../../../contracts/chat.js";
import { chatServiceWith, fakeConnector } from "../../../test/chat-fakes.js";
import { stubAreaServices } from "../../../test/area-services.js";
import { configureHttpApp, createHttpApp } from "../server.js";

const KEY = "test-key-0123456789";
const PORT = 4848;
const HEADERS = { host: `127.0.0.1:${String(PORT)}`, [AUTH.headerName]: KEY };

describe("chat routes", () => {
  let app: FastifyInstance;
  let launches: ReturnType<typeof fakeConnector>["launches"];

  const send = (method: "GET" | "POST" | "PATCH" | "PUT", url: string, payload?: object) =>
    app.inject({ method, url, headers: HEADERS, ...(payload === undefined ? {} : { payload }) });

  const start = async (): Promise<ChatSessionSummary> => (await send("POST", CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json<ChatSessionSummary>();

  beforeEach(async () => {
    const claude = fakeConnector("claude");
    const codex = fakeConnector("codex");
    launches = claude.launches;
    app = createHttpApp(false);
    await configureHttpApp(app, { key: KEY, port: () => PORT, uiRoot: "/nonexistent-ui", services: stubAreaServices({ chat: chatServiceWith([claude.connector, codex.connector]) }) });
  });

  afterEach(async () => {
    await app.close();
  });

  it("starts a conversation, sends it a message and reads its transcript back", async () => {
    const session = await start();
    expect((await send("GET", CHAT_PATHS.sessions)).json()).toMatchObject({ hosts: ["claude", "codex"], sessions: [{ id: session.id }] });
    const sent = await send("POST", CHAT_PATHS.messages(session.id), { text: "What changed?" });
    expect(sent.statusCode).toBe(202);
    expect(launches[0]?.sent).toEqual(["What changed?"]);
    const transcript = await send("GET", `/api/chat/sessions/${session.id}/transcript`);
    expect(transcript.headers["content-type"]).toContain("text/markdown");
    expect(transcript.body).toContain("What changed?");
    expect((await send("POST", `/api/chat/sessions/${session.id}/stop`)).statusCode).toBe(204);
    expect((await send("GET", "/api/chat/sessions/no-such-session")).statusCode).toBe(404);
  });

  it("moves a conversation to another agent or model, and refuses a change that names neither", async () => {
    const session = await start();
    const moved = await send("PATCH", `/api/chat/sessions/${session.id}`, { host: "codex", model: "" });
    expect(moved.json()).toMatchObject({ host: "codex", model: null });
    const refusals = [
      await send("PATCH", `/api/chat/sessions/${session.id}`, {}),
      await send("PATCH", `/api/chat/sessions/${session.id}`, { host: "notepad" }),
      await send("PATCH", `/api/chat/sessions/${session.id}`, { model: 5 }),
    ];
    expect(refusals.map((refused) => [refused.statusCode, refused.json<{ detail: string }>().detail])).toEqual([
      [400, "name a host, a model or both"],
      [400, "host must be one of the chat agents"],
      [400, "model must be text, or null for the host's default"],
    ]);
  });

  it("refuses a message, an answer or a receipt that is missing what it needs", async () => {
    const session = await start();
    const refusals = [
      await send("POST", CHAT_PATHS.messages(session.id), {}),
      await send("POST", `/api/chat/sessions/${session.id}/answers`, { decision: "allow" }),
      await send("POST", `/api/chat/sessions/${session.id}/answers`, { requestId: "r1", decision: "maybe" }),
      await send("POST", `/api/chat/sessions/${session.id}/answers`, { requestId: "r1", decision: "allow", answers: { "Which?": 3 } }),
      await send("POST", `/api/chat/sessions/${session.id}/answers`, { requestId: "r1", decision: "deny", message: "No." }),
      await send("POST", CHAT_PATHS.catalogReceipts, { callId: "c1" }),
    ];
    for (const refused of refusals) {
      expect(refused.statusCode).toBe(400);
      expect(refused.json()).toMatchObject({ error: ERROR_CODES.invalidRequest });
    }
    expect(refusals[4]?.json<{ detail: string }>().detail).toContain("no question or permission r1");
  });
});
