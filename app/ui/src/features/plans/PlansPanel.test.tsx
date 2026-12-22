import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { CHAT_PATHS } from "@contracts/chat";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PlansPanel } from "./PlansPanel";

const PROJECT = "p1";

/** What the app sent to start a conversation, in order. */
let sent: unknown[];
let refused: boolean;
let templatesFail: boolean;

const openWindow = async () => {
  renderWithProviders(<MemoryRouter><PlansPanel projectId={PROJECT} /></MemoryRouter>);
  await userEvent.click((await screen.findAllByRole("button", { name: "New plan" }))[0] ?? document.body);
  return within(await screen.findByTestId("new-plan-dialog"));
};

describe("the New plan window of a project", () => {
  beforeEach(() => {
    sent = [];
    refused = false;
    templatesFail = false;
    stubFetch(({ url, method, body }) => {
      if (url.startsWith(CHAT_PATHS.sessions)) {
        if (method !== "POST") return Response.json({ hosts: ["claude"], sessions: [] });
        sent.push(body);
        return refused ? Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError }) : Response.json({ id: "s1" });
      }
      if (url.endsWith("/plans")) return Response.json({ plans: [] });
      if (url.endsWith("/contract-templates")) return templatesFail ? Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError }) : Response.json({ contracts: [], items: [], profiles: [] });
      if (url.endsWith("/api/agents")) return Response.json(overviewOf(["claude"]));
      if (url.endsWith("/api/agents/claude")) return Response.json(agentOf("claude"));
      return Response.json({});
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it.each([
    ["Anything that helps", /Hunt/],
    ["Quality only", /Quality/],
  ])("has an agent find the work for the hours given: %s", async (sought, skill) => {
    const dialog = await openWindow();
    const find = dialog.getByRole("button", { name: "Find the work" });
    await userEvent.click(dialog.getByRole("radio", { name: sought }));
    expect(find).toBeDisabled();
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(find);
    await waitFor(() => { expect(sent).toEqual([{ host: "claude", purpose: "plan", projectId: PROJECT }, { text: expect.stringMatching(skill) as string }]); });
    expect(sent[1]).toEqual({ text: expect.stringContaining("5") as string });
    await waitFor(() => { expect(screen.queryByTestId("new-plan-dialog")).toBeNull(); });
  });

  it("says that there is nothing to pick a plan's contract from when the catalogs cannot be read", async () => {
    templatesFail = true;
    const dialog = await openWindow();
    expect(await dialog.findByText(/could not be read, so a new plan takes the ones in use/)).toBeInTheDocument();
  });

  it("keeps the window open with the reason when the conversation does not start", async () => {
    refused = true;
    const dialog = await openWindow();
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(dialog.getByRole("button", { name: "Find the work" }));
    expect(await dialog.findAllByRole("alert")).toHaveLength(1);
  });
});
