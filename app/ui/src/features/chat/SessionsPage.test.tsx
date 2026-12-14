import type { ChatSessionSummary } from "@contracts/chat";
import { screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { SessionsPage } from "./SessionsPage";

const SESSION: ChatSessionSummary = {
  id: "s1",
  host: "cursor",
  connection: null,
  model: "gpt-5.5-none",
  effort: null,
  purpose: "assistant",
  projectId: null,
  runId: null,
  title: "Which model are you?",
  state: "ended",
  createdAt: "2026-12-14T18:00:00Z",
  character: { character: null, from: null },
};

describe("the sessions list", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names each conversation's agent and model as the pickers do", async () => {
    const cursor = agentOf("cursor", [], {
      connections: [connectionOf("sign-in", { models: [
        modelOf("gpt-5.5-high", { label: "GPT-5.5 1M High", carriedEffort: "high" }),
        modelOf("gpt-5.5-none", { label: "GPT-5.5 1M None", carriedEffort: "none" }),
      ] })],
    });
    stubFetch(({ url }) => {
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["cursor"], sessions: [SESSION] });
      if (url === "/api/agents") return Response.json(overviewOf(["cursor"], { titles: { cursor: "Cursor" } }));
      if (url === "/api/agents/cursor") return Response.json(cursor);
      return new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <SessionsPage />
      </MemoryRouter>,
    );
    expect(await screen.findByText("Cursor · GPT-5.5 1M")).toBeInTheDocument();
  });
});
