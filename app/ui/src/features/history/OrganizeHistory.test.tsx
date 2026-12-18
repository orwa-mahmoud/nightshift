import { HTTP_STATUS } from "@contracts/api";
import { CHAT_PATHS } from "@contracts/chat";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { OrganizeHistory } from "./OrganizeHistory";

let calls: StubRequest[];
let installed: string[];

beforeEach(() => {
  calls = [];
  installed = ["claude"];
  stubFetch((request) => {
    const { url, method } = request;
    if (method !== "GET") {
      calls.push(request);
      if (url === CHAT_PATHS.sessions) return Response.json({ id: "s9" }, { status: HTTP_STATUS.created });
      return Response.json({ accepted: true, queued: false }, { status: HTTP_STATUS.accepted });
    }
    if (url === "/api/agents") return Response.json(overviewOf(installed, { titles: { claude: "Claude Code" } }));
    if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
    return new Response(null, { status: HTTP_STATUS.notFound });
  });
});

const body = (request: StubRequest | undefined): unknown => request?.body;

describe("organizing a project's history", () => {
  it.each([
    ["Organize history", "organize-history"],
    ["History cleanup", "history-cleanup"],
  ])("%s starts a review conversation about the project that follows the %s skill", async (button, skill) => {
    renderWithProviders(
      <MemoryRouter>
        <OrganizeHistory projectId="p1" />
      </MemoryRouter>,
    );
    await userEvent.click(await screen.findByRole("button", { name: button }));
    await waitFor(() => { expect(calls).toHaveLength(2); });
    expect(calls[0]?.url).toBe(CHAT_PATHS.sessions);
    expect(body(calls[0])).toEqual({ host: "claude", purpose: "review", projectId: "p1" });
    expect(calls[1]?.url).toBe(CHAT_PATHS.messages("s9"));
    expect((body(calls[1]) as { text: string }).text).toContain(skill);
  });

  it("starts nothing and says why when no agent has the plugin", async () => {
    installed = [];
    renderWithProviders(
      <MemoryRouter>
        <OrganizeHistory projectId="p1" />
      </MemoryRouter>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Organize history" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(calls).toEqual([]);
  });
});
