import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { type Decision, DECISION_STATES } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { LiveCards } from "./LiveCards";

const NOW = Date.parse("2026-12-13T02:00:00Z");
const UNTIL = NOW / 1000 + 5 * 60;

const ASKED: Decision = {
  id: "k7qm",
  title: "Keep the column name",
  kind: "decision",
  status: "open",
  state: DECISION_STATES.open,
  shift: "export-notes",
  item: "n2co",
  by: "",
  computer: "",
  created: "2026-12-13 06:00 (UTC+04:00)",
  answered: "",
  answeredAt: "",
  answer: "",
  archived: false,
  notice: false,
  text: "Renaming it would break the one reader. Default: keep the heading.",
  path: "shifts/export-notes/inbox/decisions/keep-the-column-name-k7qm.md",
  receipt: null,
  ask: { until: UNTIL, onTimeout: "default", state: "shown" },
  itemTitle: null, followUp: false, priority: null, tags: [],
};
/** A decision parked by a shift that does not ask live. */
const PARKED: Decision = { ...ASKED, id: "p0rk", title: "Rename the folder", ask: null };

const PROJECTS: ProjectsResponse = { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", records: ".nightshift", state: "ready" }] };

interface Server {
  decisions: Decision[];
  readonly answers: StubRequest[];
  /** What the next answer meets: it takes effect, another window's did first, or the line drops after it took effect. */
  next: "accept" | "lost" | "dropped";
}

const serve = (decisions: Decision[]): Server => {
  const server: Server = { decisions, answers: [], next: "accept" };
  stubFetch((request) => {
    if (request.url === "/api/projects") return Response.json(PROJECTS);
    if (request.method === "GET") return Response.json({ decisions: server.decisions });
    if (!request.url.includes("/decisions/")) return new Response(null, { status: HTTP_STATUS.noContent });
    server.answers.push(request);
    const body = request.body as { answer: string; note?: string };
    const status = body.answer === "approve" ? "approved" : body.answer === "reject" ? "rejected" : "answered";
    const mine: Decision = { ...ASKED, status, state: status, by: "Ana", answer: body.note ?? "" };
    if (server.next === "lost") {
      const theirs: Decision = { ...ASKED, status: "rejected", state: DECISION_STATES.rejected, by: "Bo", answer: "Not this way." };
      server.decisions = [theirs];
      return Response.json({ error: ERROR_CODES.decisionAnswered, decision: theirs }, { status: HTTP_STATUS.conflict });
    }
    server.decisions = [mine];
    if (server.next === "dropped") {
      server.next = "accept";
      return Promise.reject(new TypeError("the line dropped"));
    }
    return Response.json({ decision: mine });
  });
  return server;
};

describe("a decision a shift asks about, live", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: NOW });
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("shows a card with the question and the time left, and none for a decision that was only parked", async () => {
    serve([ASKED, PARKED]);
    renderWithProviders(<LiveCards />);
    const card = await screen.findByTestId("live-card");
    expect(screen.getAllByTestId("live-card")).toHaveLength(1);
    expect(within(card).getByText("Keep the column name")).toBeInTheDocument();
    expect(within(card).getByText("harbor · export-notes")).toBeInTheDocument();
    expect(within(card).getByTestId("card-countdown")).toHaveTextContent("5:00 left");
    act(() => { vi.advanceTimersByTime(61_000); });
    expect(within(card).getByTestId("card-countdown")).toHaveTextContent("3:59 left");
  });

  it("still shows the card where the browser refuses to make a notification from a page, as a phone's does", async () => {
    const refusing = Object.assign(vi.fn(() => { throw new TypeError("Illegal constructor"); }), { permission: "granted" });
    vi.stubGlobal("Notification", refusing);
    vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    serve([ASKED]);
    renderWithProviders(<LiveCards />);
    expect(await screen.findByTestId("live-card")).toHaveTextContent("Keep the column name");
    await waitFor(() => { expect(refusing).toHaveBeenCalled(); });
    expect(screen.getByTestId("live-card")).toBeInTheDocument();
  });

  it("reads the same deadline again after the page is loaded again", async () => {
    serve([ASKED]);
    const first = renderWithProviders(<LiveCards />);
    await screen.findByTestId("live-card");
    first.unmount();
    act(() => { vi.advanceTimersByTime(120_000); });
    renderWithProviders(<LiveCards />);
    expect(within(await screen.findByTestId("live-card")).getByTestId("card-countdown")).toHaveTextContent("3:00 left");
  });

  it("answers once, and keeps the card with the answer that took effect", async () => {
    const server = serve([ASKED]);
    renderWithProviders(<LiveCards />);
    const card = await screen.findByTestId("live-card");
    fireEvent.click(within(card).getByRole("button", { name: "Send answer" }));
    expect(within(card).getByText("Write your answer.")).toBeInTheDocument();
    expect(server.answers).toEqual([]);
    fireEvent.change(within(card).getByRole("textbox", { name: "Your answer, or a note" }), { target: { value: "Use the second one." } });
    fireEvent.click(within(card).getByRole("button", { name: "Send answer" }));
    await waitFor(() => { expect(within(card).getByTestId("card-answered")).toHaveTextContent("Answered by Ana · Use the second one."); });
    expect(server.answers).toHaveLength(1);
    expect(server.answers[0]?.body).toMatchObject({ answer: "answer", note: "Use the second one." });
    expect((server.answers[0]?.body as { submission: string }).submission).toMatch(/^[0-9a-f-]{36}$/);
    fireEvent.click(within(card).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByTestId("live-card")).toBeNull();
  });

  it("tells the person whose answer came second that it did not take effect, and shows the one that did", async () => {
    const server = serve([ASKED]);
    server.next = "lost";
    renderWithProviders(<LiveCards />);
    const card = await screen.findByTestId("live-card");
    fireEvent.click(within(card).getByRole("button", { name: "Approve the default" }));
    expect(await within(card).findByTestId("card-lost")).toHaveTextContent("Another answer took effect first. Yours was not applied.");
    await waitFor(() => { expect(within(card).getByTestId("card-answered")).toHaveTextContent("Rejected by Bo · Not this way."); });
    expect(within(card).queryByRole("button", { name: "Approve the default" })).toBeNull();
  });

  it("sends the same press again after a lost acknowledgement, under the same name", async () => {
    const server = serve([ASKED]);
    server.next = "dropped";
    renderWithProviders(<LiveCards />);
    const card = await screen.findByTestId("live-card");
    fireEvent.click(within(card).getByRole("button", { name: "Reject" }));
    // The answer took effect but the window never heard: the person sends it again, and the
    // second sending carries the first one's name, so it can only count once.
    fireEvent.click(await within(card).findByRole("button", { name: "Try again" }));
    await waitFor(() => { expect(server.answers).toHaveLength(2); });
    await waitFor(() => { expect(within(card).getByTestId("card-answered")).toHaveTextContent("Rejected by Ana"); });
    const names = new Set(server.answers.map((request) => (request.body as { submission: string }).submission));
    expect(names.size).toBe(1);
  });

  it("says what the shift did when the time ran out, and still takes a late answer", async () => {
    const out = { ...ASKED, ask: { until: NOW / 1000 - 30, onTimeout: "default" as const, state: "default-applied" as const } };
    const waiting: Decision = { ...ASKED, id: "w8it", title: "Pick the store", ask: { until: NOW / 1000 - 30, onTimeout: "wait", state: "waiting" } };
    serve([out, waiting]);
    renderWithProviders(<LiveCards />);
    const [first, second] = await screen.findAllByTestId("live-card");
    expect(within(first ?? document.body).getByTestId("card-timeout")).toHaveTextContent("Default applied");
    expect(within(first ?? document.body).getByText(/An answer now reaches the shift as a follow-up/)).toBeInTheDocument();
    expect(within(first ?? document.body).getByRole("button", { name: "Approve the default" })).toBeEnabled();
    expect(within(second ?? document.body).getByTestId("card-timeout")).toHaveTextContent("The shift is waiting");
    expect(within(second ?? document.body).queryByText(/follow-up/)).toBeNull();
  });
});
