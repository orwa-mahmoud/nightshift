import type { ProjectsResponse } from "@contracts/projects";
import { leftToRight } from "@core/direction";
import type { CleaningAnswer, NamingRecord, PromoteAnswer, Room, SecretRecord, SharingChangeAnswer, SharingState } from "@contracts/sharing";
import { ActionCatalog } from "@shared/catalog/catalog";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { Sharing } from "./Sharing";

const ROOT = "/work/harbor";
const PLAN = `${ROOT}/.nightshift/plans/harbor.md`;
const RECEIPT = `${ROOT}/.nightshift/shifts/night/receipts/item-1.md`;
const RULES = `${ROOT}/.nightshift/rules.md`;
const NOTE = `${ROOT}/.nightshift/plans/notes.md`;

const NAMES_COMPUTER: NamingRecord = { path: RECEIPT, paths: true, conversations: 2, fixed: null };
const NAMING_SETTINGS: NamingRecord = { path: `${ROOT}/.nightshift/rules.json`, paths: true, conversations: 0, fixed: "settings" };

const STATE: SharingState = {
  solo: true,
  categories: [
    { category: "plans", choice: "shared", paths: [{ path: PLAN, key: "plan", choice: "shared", git: "tracked", ownChoice: false }, { path: NOTE, key: "plan", choice: "personal", git: "ignored", ownChoice: true }] },
    { category: "receipts", choice: "personal", paths: [{ path: RECEIPT, key: "receipt", choice: "personal", git: "tracked", ownChoice: false }] },
    { category: "rules", choice: "shared", paths: [{ path: RULES, key: "rules", choice: "shared", git: "untracked", ownChoice: false }] },
  ],
  unfollowable: [{ from: PLAN, to: `${ROOT}/.nightshift/shifts/night/evidence/shot.png`, why: "missing" }],
  reconstructable: [RULES],
  repository: `${ROOT}/.nightshift`,
  sensitive: [{ path: `${ROOT}/.nightshift/.env`, kind: "environment" }],
  naming: [],
  secrets: [],
  pulled: [
    { path: RULES, category: "rules", revision: "b2c3", before: "a1b2" },
    { path: PLAN, category: "plans", revision: "f00d", before: null },
  ],
};

const PREVIEW: SharingChangeAnswer = {
  managedBefore: ["# nightshift sharing — begin", "shifts/*/receipts/", "# nightshift sharing — end"],
  managedAfter: ["# nightshift sharing — begin", "plans/", "# nightshift sharing — end"],
  sharing: [RECEIPT],
  keeping: [PLAN],
  stillTracked: [PLAN],
  unexpected: [],
  unshareable: [RULES],
  leftOutBy: { file: ".gitignore", line: ".nightshift/" },
  sensitive: [],
  naming: [NAMES_COMPUTER, NAMING_SETTINGS],
  secrets: [],
  applied: false,
};

const APPLIED: SharingChangeAnswer = { ...PREVIEW, unexpected: [`${ROOT}/.nightshift/shifts/night/shift.log`], applied: true };

const ROOM: Room = {
  path: "/home/me/.nightshift/rooms/p1",
  history: false,
  overrides: [
    { key: "scratchpad", path: "/home/me/scratch", refused: null },
    { key: "plan", path: "/home/me/plans", refused: "the project shares it" },
  ],
  records: ["plans/draft.md", "plans/notes.md"],
};

const PROMOTE_PREVIEW: PromoteAnswer = {
  from: "/home/me/.nightshift/rooms/p1/plans/notes.md",
  to: NOTE,
  dependencies: ["/home/me/.nightshift/rooms/p1/plans/draft.md"],
  sensitive: [{ path: "/home/me/.nightshift/rooms/p1/plans/notes.md", kind: "secret" }],
  applied: false,
};

const PROJECTS: ProjectsResponse = { listPath: "/home/projects.md", projects: [{ id: "p1", name: "harbor", path: ROOT, records: ".nightshift", state: "ready" }] };

let posts: { url: string; body: unknown }[];
/** Whether each POST came as the person's own click. */
let clicked: boolean[];

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <Sharing projectId="p1" />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

/** Picks one of the records the room holds. */
const pickRecord = async (record: string) => {
  await userEvent.click(screen.getByRole("combobox", { name: "Record" }));
  await userEvent.click(await screen.findByRole("option", { name: record }));
};

const bodyOf = (body: unknown): Record<string, unknown> => (typeof body === "object" && body !== null ? Object.fromEntries(Object.entries(body)) : {});

describe("Sharing", () => {
  beforeEach(() => {
    posts = [];
    clicked = [];
    stubFetch(({ url, method, body, headers }) => {
      if (method === "POST") {
        posts.push({ url, body });
        clicked.push(headers.get(PERSON_CLICK_HEADER) === "1");
      }
      if (url === "/api/projects/p1/sharing") return Response.json(STATE);
      if (url === "/api/projects/p1/sharing/change") return Response.json(bodyOf(body).apply === true ? APPLIED : PREVIEW);
      if (url === "/api/projects/p1/sharing/clean") return Response.json({ cleaning: [NAMES_COMPUTER], left: [], secrets: [], leftSecrets: [], applied: true } satisfies CleaningAnswer);
      if (url === "/api/projects/p1/room") return Response.json(ROOM);
      if (url === "/api/projects/p1/room/history") return Response.json({ ...ROOM, history: true });
      if (url === "/api/projects/p1/room/promote") return Response.json(bodyOf(body).apply === true ? { ...PROMOTE_PREVIEW, applied: true } : PROMOTE_PREVIEW);
      if (url === "/api/projects") return Response.json(PROJECTS);
      return new Response(null, { status: 404 });
    });
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows each category and path with what Git holds, the links others cannot follow, and what should not be shared", async () => {
    start();
    expect(await screen.findByTestId("sharing-solo")).toBeInTheDocument();
    expect(within(screen.getByTestId("sharing-repository")).getByText(`${ROOT}/.nightshift`)).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Who gets Plans" })).toHaveValue("shared");
    expect(screen.getByRole("combobox", { name: "Who gets Receipts" })).toHaveValue("personal");
    const note = screen.getByRole("combobox", { name: "Who gets .nightshift/plans/notes.md" });
    expect(note).toHaveValue("personal");
    // The files of a category that all follow it stay folded until asked for.
    for (const files of screen.getAllByRole("button", { name: /files? (or|and) folders?/, expanded: false })) fireEvent.click(files);
    const noteRow = within(note.closest("[data-testid='sharing-path']") ?? document.body);
    expect(noteRow.getByText("Left out of Git")).toBeInTheDocument();
    expect(screen.getAllByTestId("sharing-git").map((badge) => badge.textContent)).toEqual(["In Git", "Left out of Git", "In Git", "Not in Git yet"]);
    const link = within(screen.getByTestId("sharing-unfollowable"));
    expect(link.getByText(".nightshift/shifts/night/evidence/shot.png")).toBeInTheDocument();
    expect(link.getByText("It points at a path that does not exist.")).toBeInTheDocument();
    const sensitive = within(screen.getByTestId("sharing-sensitive"));
    expect(sensitive.getByText(".nightshift/.env")).toBeInTheDocument();
    expect(sensitive.getByText("Environment settings")).toBeInTheDocument();
    expect(posts).toEqual([]);
  });

  it("previews exactly the category and path choices the person made, and a preview applies nothing", async () => {
    start();
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Who gets Receipts" }), "shared");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Who gets .nightshift/plans/harbor.md" }), "personal");
    // Set back to what is in force, a choice leaves the change.
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Who gets Rules" }), "personal");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Who gets Rules" }), "shared");
    expect(screen.getByTestId("sharing-pending")).toHaveTextContent("2 changes not applied yet.");
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    const change = await screen.findByTestId("sharing-change");
    expect(posts).toEqual([
      {
        url: "/api/projects/p1/sharing/change",
        body: { set: [{ target: "receipts", choice: "shared" }, { target: PLAN, choice: "personal" }], apply: false },
      },
    ]);
    expect(change).toHaveTextContent("plans/");
    expect(within(screen.getByTestId("sharing-will-share")).getByText(".nightshift/shifts/night/receipts/item-1.md")).toBeInTheDocument();
    const tracked = within(screen.getByTestId("sharing-still-tracked"));
    expect(tracked.getByText(".nightshift/plans/harbor.md")).toBeInTheDocument();
    expect(tracked.getByText(/Leaving a file out from now on does not take it back/)).toBeInTheDocument();
    expect(within(screen.getByTestId("sharing-unshareable")).getByText(".nightshift/rules.md")).toBeInTheDocument();
    expect(screen.queryByTestId("sharing-applied")).toBeNull();
  });

  it("takes no other choice while a change is previewed, so what is applied is what was chosen", async () => {
    let answer: (response: Response) => void = () => undefined;
    const previewed = new Promise<Response>((resolve) => { answer = resolve; });
    stubFetch(({ url, method }) => {
      if (method === "POST") return previewed;
      return Response.json(url === "/api/projects/p1/sharing" ? STATE : url === "/api/projects" ? PROJECTS : ROOM);
    });
    start();
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Who gets Receipts" }), "shared");
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    const rules = screen.getByRole("combobox", { name: "Who gets Rules" });
    await waitFor(() => { expect(rules).toBeDisabled(); });
    answer(Response.json(PREVIEW));
    await screen.findByTestId("sharing-change");
    expect(rules).toBeEnabled();
  });

  it("applies the previewed change and shows the tracked files the index now holds unexpectedly", async () => {
    start();
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Who gets Receipts" }), "shared");
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    await screen.findByTestId("sharing-change");
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    const unexpected = within(await screen.findByTestId("sharing-unexpected"));
    expect(posts.at(-1)).toEqual({ url: "/api/projects/p1/sharing/change", body: { set: [{ target: "receipts", choice: "shared" }], apply: true } });
    // The preview goes as a plain request; the apply, the person's own click, says so.
    expect(clicked).toEqual([false, true]);
    expect(unexpected.getByText(".nightshift/shifts/night/shift.log")).toBeInTheDocument();
    expect(unexpected.getByRole("button", { name: "Take them out of Git" })).toBeEnabled();
    expect(screen.getByTestId("sharing-applied")).toHaveTextContent("Your team sees the change once you commit and push it.");
  });

  it("asks once after sharing whether the person signs, and keeps a no without turning anything on", async () => {
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") posts.push({ url, body });
      if (url === "/api/projects/p1/sharing") return Response.json(STATE);
      if (url === "/api/projects/p1/sharing/change") return Response.json(bodyOf(body).apply === true ? { ...APPLIED, offerSigning: true } : PREVIEW);
      if (url === "/api/projects/p1/room") return Response.json(ROOM);
      if (url === "/api/projects") return Response.json(PROJECTS);
      return new Response(null, { status: 404 });
    });
    start();
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Who gets Receipts" }), "shared");
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    await screen.findByTestId("sharing-change");
    expect(screen.queryByTestId("sign-offer")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    const offer = within(await screen.findByTestId("sign-offer"));
    await userEvent.click(offer.getByRole("button", { name: "No, thanks" }));
    await waitFor(() => { expect(screen.queryByTestId("sign-offer")).toBeNull(); });
    expect(posts.at(-1)?.body).toMatchObject({ declineSigning: true, apply: false });
    expect(posts.some(({ url }) => url === "/api/settings/person")).toBe(false);
  });

  it("lists the files that seem to hold a password by kind and line, cleans the ones it may write, and takes any of them out of Git with an agent", async () => {
    const signed = `${ROOT}/.nightshift/shifts/night/events.jsonl`;
    const secrets: SecretRecord[] = [
      { path: RECEIPT, finds: [{ kind: "password", line: 12 }, { kind: "key", line: 20 }], fixed: null },
      { path: signed, finds: [{ kind: "token", line: 3 }], fixed: "signed" },
    ];
    const own = `${ROOT}/.nightshift/plans/lamp.txt`;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") posts.push({ url, body });
      if (url === "/api/projects/p1/sharing") return Response.json({ ...STATE, secrets, own: [own] });
      if (url === "/api/projects/p1/sharing/take-out") return Response.json({ sessionId: "s1" });
      if (url === "/api/projects/p1/sharing/clean") return Response.json({ cleaning: [], left: [], secrets, leftSecrets: [], applied: true } satisfies CleaningAnswer);
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/chat/sessions") return Response.json({ sessions: [] });
      return Response.json(url === "/api/projects" ? PROJECTS : ROOM);
    });
    start();
    const [receipt] = await screen.findAllByTestId("sharing-secret");
    expect(receipt).toHaveTextContent(/password.*12.*key.*20/i);
    expect(within(screen.getByTestId("sharing-own")).getByText(".nightshift/plans/lamp.txt")).toBeInTheDocument();
    const clean = screen.getByRole("button", { name: "Take out of the text" });
    await userEvent.click(screen.getByRole("checkbox", { name: `Choose ${leftToRight(".nightshift/shifts/night/events.jsonl")}` }));
    // A file with signed lines is never written again, but it can leave Git.
    expect(clean).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: `Choose ${leftToRight(".nightshift/shifts/night/receipts/item-1.md")}` }));
    await userEvent.click(clean);
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/sharing/clean", body: { paths: [RECEIPT] } }]); });
    await userEvent.click(screen.getByRole("button", { name: "Take them out of Git" }));
    await waitFor(() => { expect(posts.at(-1)).toEqual({ url: "/api/projects/p1/sharing/take-out", body: { host: "claude", files: [RECEIPT, signed], title: "Take files out of Git" } }); });
  });

  it("shows which records a change would share name the computer, and cleans only the ones the person chose, before anything is applied", async () => {
    const catalog = start();
    await userEvent.selectOptions(await screen.findByRole("combobox", { name: "Who gets Receipts" }), "shared");
    expect(screen.queryByTestId("sharing-naming")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    const [receipt, settings] = await screen.findAllByTestId("sharing-naming");
    expect(receipt).toHaveTextContent("A path of your computer");
    expect(receipt).toHaveTextContent("2 conversations");
    expect(within(settings ?? document.body).queryByRole("checkbox")).toBeNull();
    const refused = await catalog.execute({ key: "sharing.clean", args: { projectId: "p1", paths: [RECEIPT] }, idempotencyKey: "agent-clean" });
    expect(refused.status).toBe("rejected");
    const clean = screen.getByRole("button", { name: "Clean the selected" });
    expect(clean).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: `Clean ${leftToRight(".nightshift/shifts/night/receipts/item-1.md")}` }));
    expect(posts).toHaveLength(1);
    await userEvent.click(clean);
    await screen.findByTestId("sharing-cleaned");
    expect(posts[1]).toEqual({ url: "/api/projects/p1/sharing/clean", body: { paths: [RECEIPT] } });
    // The preview is read again, so what is left to clean is current; nothing is applied.
    expect(posts[2]).toEqual({ url: "/api/projects/p1/sharing/change", body: { set: [{ target: "receipts", choice: "shared" }], apply: false } });
    expect(clicked).toEqual([false, true, false]);
  });

  it("tells what others changed since the last start, with nothing to accept", async () => {
    start();
    const rows = await screen.findAllByTestId("sharing-pulled");
    expect(rows[0]).toHaveTextContent(`Revision ${leftToRight("b2c3")} · at your last start: ${leftToRight("a1b2")}`);
    expect(rows[1]).toHaveTextContent("new since your last start");
    for (const row of rows) expect(within(row).queryByRole("checkbox")).toBeNull();
  });

  it("shows the room outside the project, and gives it its own history only when asked", async () => {
    start();
    expect(await screen.findByTestId("room-location")).toHaveTextContent("/home/me/.nightshift/rooms/p1");
    expect(screen.getByTestId("room-history")).toHaveTextContent("It keeps no history of its own.");
    const overrides = screen.getAllByTestId("room-override");
    expect(within(overrides[0] ?? document.body).getByText("scratchpad")).toBeInTheDocument();
    expect(within(overrides[0] ?? document.body).queryByTestId("room-override-refused")).toBeNull();
    expect(within(overrides[1] ?? document.body).getByTestId("room-override-refused")).toHaveTextContent("Not moved: the project shares it");
    expect(posts).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Give it its own history" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/room/history", body: {} }]); });
    expect(clicked).toEqual([true]);
  });

  it("previews a promote with its links and sensitive content before anything is copied", async () => {
    start();
    await screen.findByTestId("room-location");
    await pickRecord("plans/notes.md");
    expect(screen.queryByRole("button", { name: "Copy it into the project" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    const preview = within(await screen.findByTestId("room-promote-preview"));
    expect(posts).toEqual([{ url: "/api/projects/p1/room/promote", body: { path: "plans/notes.md", apply: false } }]);
    expect(preview.getByText("/home/me/.nightshift/rooms/p1/plans/draft.md")).toBeInTheDocument();
    expect(preview.getByText("A secret")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Copy it into the project" }));
    await screen.findByTestId("room-promoted");
    expect(posts.at(-1)).toEqual({ url: "/api/projects/p1/room/promote", body: { path: "plans/notes.md", apply: true } });
  });

  it("keeps the record picked while the preview of another one was on its way", async () => {
    start();
    await screen.findByTestId("room-location");
    await pickRecord("plans/notes.md");
    const answer = holdRequests("POST");
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await pickRecord("plans/draft.md");
    answer();
    await waitFor(() => { expect(posts).toHaveLength(1); });
    await waitFor(() => { expect(screen.getByRole("button", { name: "Preview" })).toBeEnabled(); });
    expect(screen.getByRole("combobox", { name: "Record" })).toHaveValue("plans/draft.md");
    expect(screen.queryByTestId("room-promote-preview")).toBeNull();
  });

  it("asks for a new promote preview once another record is picked", async () => {
    start();
    await screen.findByTestId("room-location");
    await pickRecord("plans/notes.md");
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await screen.findByTestId("room-promote-preview");
    await pickRecord("plans/draft.md");
    expect(screen.queryByRole("button", { name: "Copy it into the project" })).toBeNull();
  });

  it("previews for an agent without asking, and refuses every change an agent asks for: only the person's click applies one", async () => {
    const catalog = start();
    await screen.findByTestId("sharing-solo");
    await screen.findByTestId("room-location");
    const preview = await catalog.execute({ key: "sharing.preview", args: { projectId: "p1", set: [{ target: "receipts", choice: "shared" }] }, idempotencyKey: "agent-preview" });
    expect(preview.status).toBe("executed");
    expect(posts).toEqual([{ url: "/api/projects/p1/sharing/change", body: { set: [{ target: "receipts", choice: "shared" }], apply: false } }]);
    const refused = await Promise.all([
      catalog.execute({ key: "sharing.apply", args: { projectId: "p1", set: [{ target: "receipts", choice: "shared" }] }, idempotencyKey: "agent-apply" }),
      catalog.execute({ key: "room.promote", args: { projectId: "p1", path: "plans/notes.md" }, idempotencyKey: "agent-promote" }),
      catalog.execute({ key: "room.history", args: { projectId: "p1" }, idempotencyKey: "agent-history" }),
    ]);
    expect(refused.map((receipt) => receipt.status)).toEqual(["rejected", "rejected", "rejected"]);
    expect(posts).toHaveLength(1);
  });

  it("sends a path back to following its category, and lists what others can rebuild from what is shared", async () => {
    start();
    expect(within(await screen.findByTestId("sharing-reconstructable")).getByText(".nightshift/rules.md")).toBeInTheDocument();
    const note = screen.getByRole("combobox", { name: "Who gets .nightshift/plans/notes.md" });
    expect(note).toHaveValue("personal");
    await userEvent.selectOptions(note, "category");
    await userEvent.click(screen.getByRole("button", { name: "Preview the change" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/sharing/change", body: { set: [{ target: NOTE, choice: "category" }], apply: false } }]); });
    // A category has no category to follow, so its choice never offers it.
    expect(within(screen.getByRole("combobox", { name: "Who gets Plans" })).queryByRole("option", { name: /Follows its category/ })).toBeNull();
  });

  it("refuses an agent's choice to make a category follow a category", async () => {
    const catalog = start();
    await screen.findByTestId("sharing-solo");
    const receipt = await catalog.execute({ key: "sharing.preview", args: { projectId: "p1", set: [{ target: "plans", choice: "category" }] }, idempotencyKey: "agent-follow" });
    expect(receipt.status).toBe("failed");
    expect(posts).toEqual([]);
  });

  it("refuses an agent's choice for a path the project does not have", async () => {
    const catalog = start();
    await screen.findByTestId("sharing-solo");
    const receipt = await catalog.execute({ key: "sharing.preview", args: { projectId: "p1", set: [{ target: "/etc/passwd", choice: "shared" }] }, idempotencyKey: "agent-bad" });
    expect(receipt).toMatchObject({ status: "rejected", reason: "invalid-arguments" });
    expect(posts).toEqual([]);
  });
});
