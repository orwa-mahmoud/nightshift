import { HTTP_STATUS } from "@contracts/api";
import { AGENT_ROLES, ITEM_BECOMES, PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail, type ShiftsResponse } from "@contracts/shifts";
import { DECISION_STATES } from "@contracts/plans";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, MemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { type ComponentProps, useState } from "react";
import { ArchiveShift } from "./ArchiveShift";
import { NOBODY } from "./at-work";
import { ShiftsPanel } from "./ShiftsPanel";

/** The archiving of a page, which keeps whether its question is open. */
const Archiving = (props: Omit<ComponentProps<typeof ArchiveShift>, "asking" | "onAsking">) => {
  const [asking, setAsking] = useState(false);
  return <ArchiveShift {...props} asking={asking} onAsking={setAsking} />;
};

const paused = emptyShift("night", { state: SHIFT_STATES.stopped, open: 1, stopped: 2, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: null }, leaves: { items: [{ id: "aa11", title: "Wire the lamp." }, { id: "bb22", title: "Dim the lamp." }], decisions: [], findings: 2 } });
const finished = emptyShift("day", { state: SHIFT_STATES.ended, ticked: 2, leaves: { items: [], decisions: [], findings: 0 } });
const running = emptyShift("dawn", { state: SHIFT_STATES.armed, open: 1 });

const REPORT = {
  url: "https://github.com/orwa-mahmoud/nightshift/issues/new?template=bug_report.yml&harness=Cursor&version=1.0.0&host-version=Cursor&environment=macOS&what-happened=failed&repro=steps",
  fields: { harness: "Cursor", version: "1.0.0", "host-version": "Cursor 1, the app", environment: "macOS with zsh", "what-happened": "Archiving did not finish.", repro: "Steps:\nRetry." },
  removed: [] as string[],
};

const REQUIRED = ["harness", "version", "host-version", "environment", "what-happened", "repro"] as const;

/** Answers every archiving with `answer`, and keeps the addresses it was asked at. */
const archiving = (answer: (url: string) => Response, listed?: ShiftsResponse) => {
  const sent: string[] = [];
  stubFetch(({ url, method }) => {
    if (method === "POST") {
      sent.push(url);
      if (url.endsWith("/problem-reports")) return Response.json(REPORT);
      return answer(url);
    }
    if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
    if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
    if (url === "/api/chat/sessions") return Response.json({ sessions: [] });
    if (url.endsWith("/worktrees-left")) return new Response(null, { status: HTTP_STATUS.notFound });
    return listed === undefined ? new Response(null, { status: HTTP_STATUS.notFound }) : Response.json(listed);
  });
  return sent;
};

const refused = (detail: string) => Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail }, { status: HTTP_STATUS.conflict });

describe("archiving a shift from its page", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("archives a paused shift only once each item it names has a choice, sends the choices, and shows a refusal", async () => {
    const bodies: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      if (url.endsWith("/problem-reports")) return Response.json(REPORT);
      bodies.push([url, body]);
      return refused("the Reviewer still works");
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={paused} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Open findings (2) go to the project's findings.");
    expect(dialog).not.toHaveTextContent("Open decisions");
    expect(dialog).toHaveTextContent("An archived shift cannot be resumed.");
    const archive = within(dialog).getByRole("button", { name: "Archive" });
    const choose = async (item: string, choice: string) => { await userEvent.click(within(within(dialog).getByRole("radiogroup", { name: item })).getByRole("radio", { name: choice })); };
    expect(archive).toBeDisabled();
    await choose("Wire the lamp.", "Not needed");
    expect(archive).toBeDisabled();
    await choose("Dim the lamp.", "Move to Drafts");
    expect(archive).toBeEnabled();
    expect(bodies).toEqual([]);
    await userEvent.click(archive);
    const items = [{ id: "aa11", becomes: ITEM_BECOMES.notNeeded }, { id: "bb22", becomes: ITEM_BECOMES.drafts }];
    await vi.waitFor(() => { expect(bodies).toEqual([["/api/projects/p1/shifts/night/file", { items, keepDecisions: [] }]]); });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("the Reviewer still works");
    expect(within(alert).getByTestId("command-details")).toHaveAttribute("open");
    expect(within(alert).getByRole("button", { name: "Ask an agent to fix it" })).toBeInTheDocument();
  });

  it("asks about a worktree that holds something, and sends exactly what was found with the choice", async () => {
    const bodies: unknown[] = [];
    const path = "/w/hall/.nightshift/worktrees/a1";
    const server = { id: "7@1", kind: "program", name: "vite", worktree: path, shiftId: "day", addresses: [{ at: "127.0.0.1:3000", url: "http://127.0.0.1:3000/" }] };
    const other = { ...server, id: "8@1", name: "elsewhere", worktree: "/w/hall/.nightshift/worktrees/zz", shiftId: "another" };
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        bodies.push(body);
        return Response.json({ error: SHIFT_ERROR_CODES.programStays, detail: "vite" }, { status: HTTP_STATUS.conflict });
      }
      if (url.endsWith("/running")) return Response.json({ running: [server, other] });
      if (url.endsWith("/worktree-checks")) return Response.json({ goes: true, worktrees: [{ path, branch: "feat/lamp", stays: null, commits: [{ commit: "abc1234def", short: "abc1234", subject: "Leave a stray" }], loss: { files: [".env"], approval: "ab12" } }] });
      return new Response(null, { status: HTTP_STATUS.notFound });
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = within(await screen.findByRole("dialog"));
    const found = await dialog.findByTestId("worktree-finding");
    expect(found).toHaveTextContent(".env");
    expect(found).toHaveTextContent("Leave a stray");
    expect(within(found).getAllByTestId("running")).toHaveLength(1);
    expect(within(found).getByRole("link")).toHaveAttribute("href", server.addresses[0]?.url);
    const archive = dialog.getByRole("button", { name: "Archive" });
    expect(archive).toBeDisabled();
    const [goes] = within(found).getAllByRole("radio");
    await userEvent.click(goes ?? found);
    await userEvent.click(archive);
    await vi.waitFor(() => { expect(bodies).toEqual([{ items: [], keepDecisions: [], worktrees: [{ path, stays: false, programs: ["7@1"], commits: ["abc1234def"], approval: "ab12" }] }]); });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("vite");
    expect(within(alert).queryByTestId("command-details")).toBeNull();
  });

  it("offers no way to delete a worktree an agent works in, and archives with the folder left alone", async () => {
    const bodies: unknown[] = [];
    const path = "/w/hall/.nightshift/worktrees/a1";
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        bodies.push(body);
        return Response.json({ outcome: "filed", shiftId: "day~day" });
      }
      if (url.endsWith("/running")) return Response.json({ running: [{ id: "7@1", kind: "agent", name: "claude", worktree: path, shiftId: "day", addresses: [] }] });
      if (url.endsWith("/worktree-checks")) return Response.json({ goes: true, worktrees: [{ path, branch: "feat/lamp", stays: null, commits: [], loss: { files: [], approval: "ab12" } }] });
      return new Response(null, { status: HTTP_STATUS.notFound });
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = within(await screen.findByRole("dialog"));
    const found = await dialog.findByTestId("worktree-finding");
    expect(within(found).queryAllByRole("radio")).toEqual([]);
    expect(within(found).queryAllByRole("button")).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(bodies).toEqual([{ items: [], keepDecisions: [] }]); });
  });

  it("chooses for everything left at one press, and keeps what was chosen before", async () => {
    const bodies: unknown[] = [];
    const question = (id: string) => ({ id, title: id, text: id, path: `shifts/night/inbox/decisions/${id}.md`, state: DECISION_STATES.open, notice: false, item: "", itemTitle: null, shift: "night", created: "", answer: "", answeredAt: "", by: "" });
    let sendDecisions: () => void = () => undefined;
    const decisionsRead = new Promise<void>((resolve) => { sendDecisions = resolve; });
    stubFetch(async ({ url, method, body }) => {
      if (method === "POST") {
        bodies.push(body);
        return Response.json({ outcome: "filed", shiftId: "night~night" });
      }
      if (!url.endsWith("/decisions")) return new Response(null, { status: HTTP_STATUS.notFound });
      await decisionsRead;
      return Response.json({ projectId: "p1", decisions: ["d1", "d2"].map(question) });
    });
    const open = [{ id: "d1", title: "d1" }, { id: "d2", title: "d2" }, { id: "d3", title: "d3" }];
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={{ ...paused, leaves: { items: paused.leaves?.items ?? [], decisions: open, findings: 0 } }} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = within(await screen.findByRole("dialog"));
    // Whether a decision can be answered is not known yet, so none is chosen for the person.
    expect(dialog.getByRole("status")).toHaveTextContent("Still to choose: 5 of 5.");
    sendDecisions();
    await waitFor(() => { expect(dialog.getByRole("status")).toHaveTextContent("Still to choose: 4 of 5."); });
    await userEvent.click(within(dialog.getByRole("radiogroup", { name: "Dim the lamp." })).getByRole("radio", { name: "Already done" }));
    await userEvent.click(dialog.getByRole("button", { name: "Move all to Drafts" }));
    expect(dialog.getByRole("button", { name: "Archive" })).toBeDisabled();
    await userEvent.click(dialog.getByRole("button", { name: "Keep all open in the project" }));
    expect(bodies).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Archive" }));
    const items = [{ id: "aa11", becomes: ITEM_BECOMES.drafts }, { id: "bb22", becomes: ITEM_BECOMES.alreadyDone }];
    await waitFor(() => { expect(bodies).toEqual([{ items, keepDecisions: ["d1", "d2", "d3"] }]); });
  });

  it("names the program that has a file open, then offers the archive to an agent", async () => {
    stubFetch(({ url, method }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      if (url.endsWith("/problem-reports")) return Response.json(REPORT);
      return Response.json({ error: SHIFT_ERROR_CODES.fileOpen, detail: "Word" }, { status: HTTP_STATUS.conflict });
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("is open in Word");
    expect(within(alert).getByRole("button", { name: "Ask an agent to fix it" })).toBeInTheDocument();
  });

  it("opens a conversation whose first message holds the shift, what the archive said and what is still in its old place", async () => {
    const posted: { url: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posted.push({ url, body });
        if (url.endsWith("/file")) return refused("Left as it is: contract.md is still in the shift");
        if (url.endsWith("/problem-reports")) return Response.json(REPORT);
        if (url === "/api/chat/sessions") return Response.json({ id: "s1" });
        if (url === "/api/chat/sessions/s1/messages") return Response.json({ accepted: true });
      }
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/chat/sessions") return Response.json({ sessions: [] });
      return new Response(null, { status: HTTP_STATUS.notFound });
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Left as it is: contract.md is still in the shift");
    expect(alert).toHaveTextContent("Still in its old place: day");
    await within(alert).findByRole("link", { name: "Report this problem" });
    await userEvent.click(within(alert).getByRole("button", { name: "Ask an agent to fix it" }));
    await vi.waitFor(() => {
      expect(posted.map(({ url }) => url)).toEqual(["/api/projects/p1/shifts/day/file", "/api/projects/p1/problem-reports", "/api/chat/sessions", "/api/chat/sessions/s1/messages"]);
    });
    expect(posted[2]?.body).toEqual({ host: "claude", purpose: "assistant", projectId: "p1" });
    const text = (posted[3]?.body as { text: string }).text;
    expect(text).toContain("day");
    expect(text).toContain("ns archive-receipts --shift day");
    expect(text).toContain("Left as it is: contract.md is still in the shift");
    expect(text).toContain("problem.report");
  });

  it("opens the bug form from a failed archive, with every required field in the link", async () => {
    stubFetch(({ url, method }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      if (url.endsWith("/problem-reports")) return Response.json(REPORT);
      return refused("the Reviewer still works");
    });
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    const link = await screen.findByRole("link", { name: "Report this problem" });
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noreferrer");
    const href = link.getAttribute("href") ?? "";
    expect(href).toContain("/issues/new");
    expect(href).toContain("template=bug_report.yml");
    for (const id of REQUIRED) expect(href).toContain(`${id}=`);
  });

  it("archives a finished shift, saying in one line that nothing is left open", async () => {
    const sent = archiving(() => Response.json({ outcome: "filed", shiftId: "day~day" }));
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    expect(await screen.findByTestId("archive-section")).toHaveTextContent("This shift is finished.");
    await userEvent.click(screen.getByRole("button", { name: "Archive" }));
    const leaves = await screen.findByTestId("archive-leaves");
    expect(leaves).toHaveTextContent(/^Nothing is left open\. It moves to the Archive whole\.$/);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent).toEqual(["/api/projects/p1/shifts/day/file"]); });
  });

  it("leaves a person who went to another page meanwhile where they are", async () => {
    archiving(() => Response.json({ outcome: "filed", shiftId: "day~day" }));
    const router = createMemoryRouter([{ path: "/", element: <Archiving projectId="p1" shift={finished} work={NOBODY} /> }, { path: "*", element: <p>Another page</p> }]);
    renderWithProviders(<RouterProvider router={router} />);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const answer = holdRequests("POST");
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await act(() => router.navigate("/elsewhere"));
    await act(async () => {
      answer();
      await new Promise((resolve) => { setTimeout(resolve, 50); });
    });
    expect(router.state.location.pathname).toBe("/elsewhere");
  });

  it("says it cannot tell what is left open when the records could not be read", async () => {
    archiving(() => refused("unused"));
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={{ ...finished, leaves: null }} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    expect(await screen.findByTestId("archive-leaves")).toHaveTextContent("What is left open could not be read.");
  });

  it.each<[string, Partial<ShiftDetail>]>([
    ["a shift at work", { state: SHIFT_STATES.armed }],
    ["an archived shift", { place: SHIFT_PLACES.filed, archive: "day" }],
    ["one of its agents", { role: AGENT_ROLES.reviewer, parentId: "night" }],
    ["a shift that never started", { state: SHIFT_STATES.notArmed, open: 2 }],
  ])("offers no Archive on %s", (_, over) => {
    renderWithProviders(<MemoryRouter><Archiving projectId="p1" shift={{ ...finished, ...over }} work={NOBODY} /></MemoryRouter>);
    expect(screen.queryByRole("button", { name: "Archive" })).toBeNull();
  });
});

describe("archiving shifts from the Shifts tab", () => {
  afterEach(() => vi.unstubAllGlobals());

  const finishedToo = emptyShift("dusk", { state: SHIFT_STATES.ended, ticked: 1, leaves: { items: [], decisions: [{ id: "ab12", title: "Which colour?" }], findings: 0 } });
  const listed: ShiftsResponse = { projectId: "p1", shifts: [running, paused, finished, finishedToo] };
  const answered = (url: string) => Response.json({ outcome: "filed", shiftId: url.split("/").at(-2) ?? "" });

  it("archives every finished shift at once, asking about the decision one of them leaves open", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Archive the chosen shifts (2)?");
    expect(dialog).not.toHaveTextContent("Unfinished items");
    expect(dialog).not.toHaveTextContent("cannot be resumed");
    // Without a record of its own to answer, it can only be kept open, so there is nothing to choose.
    await waitFor(() => { expect(within(within(dialog).getByRole("radiogroup", { name: "Which colour?" })).getByRole("radio", { name: "Keep open in the project" })).toBeChecked(); });
    expect(within(dialog).getByRole("button", { name: "Archive" })).toBeEnabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/day/file", "/api/projects/p1/shifts/dusk/file"]); });
  });

  it("archives the shifts chosen on their cards, and one from its own card; the one at work offers neither", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    const card = async (id: string) => within((await screen.findAllByTestId("shift-card")).find((one) => one.getAttribute("data-shift") === id) ?? document.body);
    expect((await card("dawn")).queryByRole("button", { name: "Archive" })).toBeNull();
    expect((await card("dawn")).queryByRole("checkbox")).toBeNull();
    await userEvent.click((await card("night")).getByRole("checkbox", { name: "Choose night" }));
    await userEvent.click((await card("dusk")).getByRole("checkbox", { name: "Choose dusk" }));
    expect(screen.getByTestId("archive-bar")).toHaveTextContent("2 chosen");
    await userEvent.click(screen.getByRole("button", { name: "Archive chosen" }));
    const dialog = await screen.findByRole("dialog");
    for (const item of within(dialog).getAllByRole("radio", { name: "Already done" })) await userEvent.click(item);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/dusk/file", "/api/projects/p1/shifts/night/file"]); });
    await userEvent.click((await card("day")).getByRole("button", { name: "Archive" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Archive day?");
  });

  it("shows a refusal on the card of its own shift, and still archives the others, one after another", async () => {
    const sent = archiving(() => refused("the Reviewer still works"), listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.filter((url) => url.endsWith("/file"))).toHaveLength(2); });
    // Each was refused, and each card says so about its own shift.
    await vi.waitFor(() => { expect(screen.getAllByRole("alert")).toHaveLength(2); });
    for (const alert of screen.getAllByRole("alert")) {
      const title = alert.closest("[data-testid='shift-card']")?.querySelector("button")?.textContent ?? "";
      expect(alert).toHaveTextContent("the Reviewer still works");
      expect(alert).toHaveTextContent(`Still in its old place: ${title}`);
    }
  });

  it("archives the first and says on the second one's card why it is still in its old place", async () => {
    const posted: { url: string; body: unknown }[] = [];
    let filed = 0;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posted.push({ url, body });
        if (url.endsWith("/file")) {
          filed += 1;
          const id = url.split("/").at(-2) ?? "";
          return filed === 1 ? Response.json({ outcome: "filed", shiftId: id }) : refused("the Reviewer still works");
        }
        if (url.endsWith("/problem-reports")) return Response.json(REPORT);
        if (url === "/api/chat/sessions") return Response.json({ id: "s1" });
        if (url === "/api/chat/sessions/s1/messages") return Response.json({ accepted: true });
      }
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/chat/sessions") return Response.json({ sessions: [] });
      if (url.endsWith("/worktrees-left")) return Response.json({ worktrees: [], gives: [] });
      return Response.json(listed);
    });
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    const alert = await screen.findByRole("alert");
    const files = posted.filter(({ url }) => url.endsWith("/file")).map(({ url }) => url.split("/").at(-2) ?? "");
    expect(files).toHaveLength(2);
    const second = files[1];
    expect(alert.closest("[data-shift]")).toHaveAttribute("data-shift", second);
    expect(alert).toHaveTextContent("the Reviewer still works");
    expect(alert).toHaveTextContent(`Still in its old place: ${second ?? ""}`);
    await userEvent.click(within(alert).getByRole("button", { name: "Ask an agent to fix it" }));
    await vi.waitFor(() => {
      expect(posted.some(({ url }) => url === "/api/chat/sessions/s1/messages")).toBe(true);
    });
    const text = (posted.find(({ url }) => url === "/api/chat/sessions/s1/messages")?.body as { text: string }).text;
    expect(text).toContain(second ?? "");
    expect(text).toContain(`ns archive-receipts --shift ${second ?? ""}`);
    expect(text).toContain("the Reviewer still works");
  });
});
