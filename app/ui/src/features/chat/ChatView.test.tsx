import type { SessionDetail } from "@contracts/chat";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const DETAIL: SessionDetail = {
  session: { id: "s1", host: "claude", model: null, purpose: "assistant", projectId: null, title: "Which runs ended?", state: "working", createdAt: "2026-12-06T05:00:00Z" },
  entries: [
    { kind: "message", role: "person", host: null, at: "2026-12-06T05:00:00Z", text: "Which runs ended?" },
    { kind: "message", role: "agent", host: "codex", at: "2026-12-06T05:00:05Z", text: "Two runs ended." },
    { kind: "note", at: "2026-12-06T05:01:00Z", text: "moved from codex to claude" },
  ],
  pending: [{ requestId: "r1", tool: "Write", input: { file_path: "note.txt" }, questions: null }],
};

let calls: { method: string; url: string; body: unknown }[];
let failSend = false;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const start = () =>
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId="s1" place="page" />
    </MemoryRouter>,
  );

describe("a conversation", () => {
  beforeEach(() => {
    calls = [];
    failSend = false;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? "GET";
        if (method !== "GET") {
          calls.push({ method, url, body: init?.body === undefined ? undefined : JSON.parse(String(init.body)) });
          if (failSend && url.endsWith("/messages")) return json({ error: "invalid-request" }, 400);
          return method === "PATCH" ? json({ ...DETAIL.session, host: "codex" }) : new Response(null, { status: 204 });
        }
        if (url === "/api/chat/sessions") return json({ hosts: ["claude", "codex"], sessions: [DETAIL.session] });
        if (url === "/api/agents") return json({ keychainAvailable: true, agents: [] });
        return json(DETAIL);
      }),
    );
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each reply under the agent that wrote it, and the move between agents", async () => {
    start();
    expect(await screen.findByText("Two runs ended.")).toBeInTheDocument();
    expect(screen.getByText(/^codex ·/)).toBeInTheDocument();
    expect(screen.getByTestId("chat-note")).toHaveTextContent("moved from codex to claude");
  });

  it("answers a waiting permission in place", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Allow" }));
    await waitFor(() => expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/answers", body: { requestId: "r1", decision: "allow" } }]));
  });

  it("keeps the typed text when a message cannot be sent", async () => {
    failSend = true;
    start();
    const box = await screen.findByLabelText("Write a message");
    await userEvent.type(box, "Open the decisions{Enter}");
    expect(await screen.findByText("That request is missing something or has a value the app does not accept.")).toBeInTheDocument();
    expect(box).toHaveValue("Open the decisions");
  });

  it("moves the conversation to another agent from the picker", async () => {
    start();
    await screen.findByText("Two runs ended.");
    const [picker] = screen.getAllByLabelText("Agent");
    if (picker === undefined) throw new Error("the agent picker is missing");
    await userEvent.click(picker);
    await userEvent.click(await screen.findByRole("option", { name: "codex" }));
    await waitFor(() => expect(calls).toContainEqual({ method: "PATCH", url: "/api/chat/sessions/s1", body: { host: "codex" } }));
  });
});
