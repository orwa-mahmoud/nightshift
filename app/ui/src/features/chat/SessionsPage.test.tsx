import type { ChatSessionSummary } from "@contracts/chat";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ActionCatalog } from "@shared/catalog/catalog";
import { useChatPanel } from "@shared/chat/panel";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { SessionsPage } from "./SessionsPage";
import { openSearch } from "../../../test/open-search";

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
  planMode: false, skills: [], askBefore: "writes",
  createdAt: "2026-12-14T18:00:00Z",
  character: { character: null, from: null },
};

/** Which conversation the panel holds. */
const Opened = () => {
  const panel = useChatPanel();
  return <p data-testid="opened">{panel.opened ? panel.target.sessionId : ""}</p>;
};

describe("the sessions list", () => {
  // A list keeps what was searched in it in the address.
  afterEach(() => {
    window.history.replaceState(null, "", "/");
    vi.unstubAllGlobals();
  });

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
    await userEvent.type(await openSearch("Search"), "harbor");
    await userEvent.click(await screen.findByText("Ask about the harbor"));
    expect(screen.getByTestId("opened")).toHaveTextContent("s59");
  });

  it("keeps the name being typed for one when another's new name is saved late", async () => {
    let title = SESSION.title;
    stubFetch(({ url, method }) => {
      if (method === "PATCH") title = "Models";
      if (method === "PATCH") return Response.json({ ...SESSION, title });
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["cursor"], sessions: [{ ...SESSION, title }, { ...SESSION, id: "s2", title: "Harbor plan", state: "idle" }] });
      return url === "/api/agents" ? Response.json(overviewOf(["cursor"])) : new Response(null, { status: 404 });
    });
    const answer = holdRequests("PATCH");
    const catalog = new ActionCatalog();
    const saving = vi.spyOn(catalog, "execute");
    renderWithProviders(<MemoryRouter><SessionsPage /></MemoryRouter>, { catalog });
    const rename = async (one: string, typed: string) => {
      await userEvent.click(await screen.findByRole("button", { name: `More for ${one}` }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
      const name = await screen.findByRole("textbox", { name: "Name" });
      await userEvent.clear(name);
      await userEvent.type(name, typed);
    };
    await rename(SESSION.title, "Models");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await rename("Harbor plan", "Harbor, second try");
    answer();
    await act(async () => { await saving.mock.results[0]?.value; });
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Harbor, second try");
  });

  it("renames one, and deletes the ones chosen, never one still answering", async () => {
    let sessions: ChatSessionSummary[] = [SESSION, { ...SESSION, id: "s2", title: "Harbor plan", state: "idle" }, { ...SESSION, id: "s3", title: "At work", state: "working" }];
    const sent: { url: string; method: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "GET" && url === "/api/chat/sessions") return Response.json({ hosts: ["cursor"], sessions });
      if (url === "/api/agents") return Response.json(overviewOf(["cursor"]));
      if (url === "/api/agents/cursor") return Response.json(agentOf("cursor"));
      if (method === "GET") return new Response(null, { status: 404 });
      sent.push({ url, method, body });
      const id = url.split("/").at(-1);
      if (method === "DELETE") {
        sessions = sessions.filter((session) => session.id !== id);
        return new Response(null, { status: 204 });
      }
      return Response.json({ ...SESSION, title: "Models" });
    });
    renderWithProviders(<MemoryRouter><SessionsPage /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: `More for ${SESSION.title}` }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const name = await screen.findByRole("textbox", { name: "Name" });
    await userEvent.clear(name);
    await userEvent.type(name, "Models");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/chat/sessions/s1", method: "PATCH", body: { title: "Models" } }]); });

    expect(screen.getByRole("checkbox", { name: "Choose At work" })).toBeDisabled();
    for (const title of [SESSION.title, "Harbor plan"]) await userEvent.click(screen.getByRole("checkbox", { name: `Choose ${title}` }));
    await userEvent.click(within(screen.getByTestId("picked")).getByRole("button", { name: "Delete" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Delete 2 conversations?" }));
    await userEvent.click(dialog.getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(sent.slice(1).map(({ url, method }) => `${method} ${url}`)).toEqual(["DELETE /api/chat/sessions/s1", "DELETE /api/chat/sessions/s2"]); });
    await waitFor(() => { expect(screen.queryByText("Harbor plan")).toBeNull(); });
  });
});
