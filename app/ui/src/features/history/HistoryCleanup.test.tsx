import { HTTP_STATUS } from "@contracts/api";
import { CHAT_PATHS } from "@contracts/chat";
import { SHIFT_PLACES } from "@contracts/shifts";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { HistoryCleanup } from "./HistoryCleanup";

let calls: StubRequest[];
let installed: string[];
let filed: { id: string; place: string }[];

beforeEach(() => {
  calls = [];
  installed = ["claude"];
  filed = [{ id: "night~night", place: SHIFT_PLACES.filed }];
  stubFetch((request) => {
    const { url, method } = request;
    if (method !== "GET") {
      calls.push(request);
      if (url === CHAT_PATHS.sessions) return Response.json({ id: "s9" }, { status: HTTP_STATUS.created });
      return Response.json({ accepted: true, queued: false }, { status: HTTP_STATUS.accepted });
    }
    if (url === "/api/agents") return Response.json(overviewOf(installed, { titles: { claude: "Claude Code" } }));
    if (url === "/api/projects/p1/shifts") return Response.json({ projectId: "p1", shifts: filed });
    if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
    return new Response(null, { status: HTTP_STATUS.notFound });
  });
});

const body = (request: StubRequest | undefined): unknown => request?.body;

const openCleanup = async () => {
  renderWithProviders(
    <MemoryRouter>
      <HistoryCleanup projectId="p1" />
    </MemoryRouter>,
  );
  await userEvent.click(await screen.findByRole("button", { name: "Summarize history" }));
  return screen.findByRole("dialog");
};

describe("cleaning up a project's history", () => {
  it.each([
    ["keeps every original unless asked", false, "organize-history"],
    ["deletes originals only with the box the person ticked", true, "history-cleanup"],
  ])("%s", async (_, ticked, skill) => {
    await openCleanup();
    expect(calls).toEqual([]);
    const box = screen.getByRole("checkbox", { name: "Delete original records after summarizing them" });
    expect(box).not.toBeChecked();
    if (ticked) await userEvent.click(box);
    await userEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => { expect(calls).toHaveLength(2); });
    expect(calls[0]?.url).toBe(CHAT_PATHS.sessions);
    expect(body(calls[0])).toEqual({ host: "claude", purpose: "review", projectId: "p1" });
    expect(calls[1]?.url).toBe(CHAT_PATHS.messages("s9"));
    expect((body(calls[1]) as { text: string }).text).toContain(skill);
  });

  it("says that nothing is archived yet, instead of starting a conversation about nothing", async () => {
    filed = [];
    await openCleanup();
    expect(await screen.findByText(/No shift is in the Archive yet/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
  });

  it("starts nothing and says why when no agent has the plugin", async () => {
    installed = [];
    await openCleanup();
    await userEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(calls).toEqual([]);
  });
});
