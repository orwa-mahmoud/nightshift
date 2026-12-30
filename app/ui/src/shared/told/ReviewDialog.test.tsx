import type { ReviewEdit, ReviewEditState, ReviewResponse } from "@contracts/told";
import { TOLD_PATHS } from "@contracts/told";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatPanelProvider } from "../chat/panel";
import { ToldDialog } from "./ToldDialog";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const REVIEWER = "r1";

let states: Record<string, ReviewEditState>;
let sent: StubRequest[];

const editOf = (key: string, line: number, words: string, over: Partial<ReviewEdit> = {}): ReviewEdit => ({ key, path: "/p/CLAUDE.md", from: line, to: line, words, new: "", state: states[key] ?? "open", deletesFile: false, ...over });
const review = (): ReviewResponse => ({
  state: "done",
  texts: 2,
  findings: [
    { about: "contradiction", says: "Tabs and spaces are both asked for.", places: [], edits: [editOf("spaces", 4, "Indent with two spaces.")] },
    { about: "outdated", says: "There is no Makefile.", places: [], edits: [editOf("memory", 1, "Built with make.", { path: "/m/build.md", deletesFile: true })] },
  ],
});
const accepted = () => sent.filter(({ url }) => url === TOLD_PATHS.accept(REVIEWER)).map(({ body }) => body);

const findings = async (user: ReturnType<typeof userEvent.setup>) => {
  renderWithProviders(
    <MemoryRouter>
      <ChatPanelProvider>
        <ToldDialog of={{ sessionId: "s1" }} opened onClose={() => undefined} />
      </ChatPanelProvider>
    </MemoryRouter>,
  );
  await user.click(await screen.findByRole("button", { name: "Look for overlap" }));
  await user.click(await screen.findByText("The context of every agent"));
  await waitFor(() => { expect(screen.getByRole("button", { name: "Start" })).toBeEnabled(); });
  await user.click(screen.getByRole("button", { name: "Start" }));
  return screen.findByRole("dialog", { name: "What it found" });
};

describe("a second model's review of what an agent was told", () => {
  beforeEach(() => {
    states = {};
    sent = [];
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") sent.push(request);
      if (url === TOLD_PATHS.session("s1")) return json({ host: "claude", reported: true, known: true, entries: [] });
      if (url === TOLD_PATHS.reviewSize) return json({ texts: 2, tokens: 900 });
      if (url === TOLD_PATHS.reviews) return json({ sessionId: REVIEWER });
      if (url === TOLD_PATHS.review(REVIEWER)) return json(review());
      if (url === TOLD_PATHS.accept(REVIEWER)) {
        states[(request.body as { key: string }).key] = "accepted";
        return json(review());
      }
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"], { titles: { claude: "Claude Code", codex: "Codex" } }));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      return json({}, 404);
    });
  });

  it("asks for the scope the person chose, and sends one edit when it is accepted", async () => {
    const user = userEvent.setup();
    const dialog = await findings(user);
    expect(sent.find(({ url }) => url === TOLD_PATHS.reviews)?.body).toMatchObject({ sessionId: "s1", everyAgent: true, host: "claude" });
    expect(await within(dialog).findByText("Indent with two spaces.")).toBeInTheDocument();
    expect(accepted()).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Accept this edit" }));
    await waitFor(() => { expect(within(dialog).queryByRole("button", { name: "Accept this edit" })).not.toBeInTheDocument(); });
    expect(accepted()).toEqual([{ key: "spaces" }]);
  });

  it("asks again before an edit that deletes the whole file", async () => {
    const user = userEvent.setup();
    const dialog = await findings(user);
    await user.click(await within(dialog).findByRole("button", { name: "Delete the file" }));
    const question = await screen.findByRole("dialog", { name: "Delete this file?" });
    expect(question).toHaveTextContent("/m/build.md");
    expect(accepted()).toEqual([]);
    await user.click(within(question).getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(accepted()).toEqual([{ key: "memory" }]); });
  });
});
