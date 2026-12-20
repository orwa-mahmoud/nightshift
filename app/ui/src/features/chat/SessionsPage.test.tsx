import type { ChatSessionSummary } from "@contracts/chat";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useChatPanel } from "@shared/chat/panel";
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
  shiftId: null,
  title: "Which model are you?",
  state: "ended",
  createdAt: "2026-12-14T18:00:00Z",
  character: { character: null, from: null },
};

/** Which conversation the panel holds. */
const Opened = () => {
  const panel = useChatPanel();
  return <p data-testid="opened">{panel.opened ? panel.target.sessionId : ""}</p>;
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

  it("pages through a long list, finds one by its words, and opens it in the panel over the list", async () => {
    const many = Array.from({ length: 60 }, (_, index) => ({ ...SESSION, id: `s${String(index)}`, title: index === 59 ? "Ask about the harbor" : `Question ${String(index)}`, createdAt: new Date(Date.UTC(2026, 11, 14, 18, 60 - index)).toISOString() }));
    stubFetch(({ url }) => {
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["cursor"], sessions: many });
      if (url === "/api/agents") return Response.json(overviewOf(["cursor"], { titles: { cursor: "Cursor" } }));
      if (url === "/api/agents/cursor") return Response.json(agentOf("cursor"));
      return new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <SessionsPage />
        <Opened />
      </MemoryRouter>,
    );
    expect(await screen.findByText("Question 0")).toBeInTheDocument();
    expect(screen.queryByText("Ask about the harbor")).toBeNull();
    await userEvent.type(screen.getByRole("textbox", { name: "Search" }), "harbor");
    await userEvent.click(await screen.findByText("Ask about the harbor"));
    expect(screen.getByTestId("opened")).toHaveTextContent("s59");
  });
});
