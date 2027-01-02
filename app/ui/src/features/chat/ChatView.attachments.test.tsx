import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { ChatAttachment, SessionDetail } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { PLAN_PATHS } from "@contracts/plans";
import { SHIFT_PATHS } from "@contracts/shifts";
import { DEFAULT_VOICE } from "@contracts/settings";
import { fillPath } from "@shared/api/paths";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const SESSION: SessionDetail["session"] = { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "plan", projectId: "p1", shiftId: null, title: "Plan the export", state: "idle", askBefore: "writes", skills: [], createdAt: "2026-12-13T05:00:00Z", character: { character: null, from: null } };
const DETAIL: SessionDetail = { session: SESSION, entries: [], pending: [], events: [], lastSeq: 0, turn: 0, partial: "", thinking: "", queue: { revision: 0, mode: "each", messages: [] } };

const attachment = (over: Partial<ChatAttachment>): ChatAttachment => ({
  id: "at1",
  kind: "upload",
  name: "shot.png",
  mediaType: "image/png",
  bytes: 2048,
  path: "/conversations/s1/at1-shot.png",
  record: null,
  present: true,
  delivery: "image",
  refusal: null,
  ...over,
});

const RECEIPT_PATH = ".nightshift/shifts/2026-12-12/receipts/3-export.md";
const SHIFT = { id: "export-notes", title: "Export notes", role: "coordinator", archive: null, state: "armed", items: [{ id: "3", number: 3, title: "Export the `notes`" }], receipts: [{ id: "3", itemId: "3", path: RECEIPT_PATH, kind: "receipt" }], evidence: [], shiftLog: { path: ".nightshift/shifts/2026-12-12/shift-log.md", lines: [] } };

/** What the server answers each upload, record and message; each test sets its own. */
let answers: { upload: (request: StubRequest) => Response; send: (request: StubRequest) => Response };
let calls: StubRequest[];
/** The projects on the person's list. */
let listed: { readonly id: string; readonly name: string; readonly path: string; readonly state: string }[];

const created = (body: unknown) => Response.json(body, { status: HTTP_STATUS.created });

beforeEach(() => {
  calls = [];
  listed = [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }];
  answers = { upload: () => created(attachment({})), send: () => Response.json({ accepted: true, queued: false }, { status: HTTP_STATUS.accepted }) };
  stubFetch((request) => {
    const { url, method } = request;
    if (method !== "GET") {
      calls.push(request);
      if (url === CHAT_PATHS.sessions) return Response.json({ ...SESSION, id: "s9", projectId: null, purpose: "assistant" });
      if (url.includes("/attachments") && method === "POST") return answers.upload(request);
      if (url.endsWith("/messages")) return answers.send(request);
      return new Response(null, { status: HTTP_STATUS.noContent });
    }
    if (url === CHAT_PATHS.sessions) return Response.json({ hosts: ["claude"], sessions: [SESSION] });
    if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
    if (url.startsWith("/api/agents/")) return new Response(null, { status: HTTP_STATUS.notFound });
    if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
    if (url === API_PATHS.projects) return Response.json({ listPath: "/list", projects: listed });
    if (url === fillPath(SHIFT_PATHS.shifts, { projectId: "p1" })) return Response.json({ projectId: "p1", shifts: [SHIFT] });
    if (url === fillPath(SHIFT_PATHS.shift, { projectId: "p1", shiftId: SHIFT.id })) return Response.json(SHIFT);
    if (url === fillPath(PLAN_PATHS.decisions, { projectId: "p1" })) return Response.json({ decisions: [] });
    if (url === fillPath(PLAN_PATHS.plans, { projectId: "p1" })) return Response.json({ plans: [] });
    return Response.json(DETAIL);
  });
});

afterEach(() => vi.unstubAllGlobals());

const open = (sessionId: string | null = "s1") =>
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId={sessionId} place="page" />
    </MemoryRouter>,
  );

const sent = () => calls.filter((call) => call.url.endsWith("/messages"));

describe("files and records in a message", () => {
  it("uploads a pasted screenshot with its type and name, previews it, and sends it by its id", async () => {
    open();
    const box = await screen.findByRole("textbox", { name: "Write a message" });
    const shot = new File(["png bytes"], "shot one.png", { type: "image/png" });
    fireEvent.paste(box, { clipboardData: { files: [shot], getData: () => "" } });

    const chip = await screen.findByTestId("attachment");
    await waitFor(() => { expect(within(chip).getByTestId("attachment-status")).toHaveTextContent("Goes as an image"); });
    expect(calls[0]).toMatchObject({ method: "POST", url: `${CHAT_PATHS.attachments("s1")}?name=shot%20one.png`, contentType: "image/png" });
    expect(calls[0]?.body).toBe(shot);
    expect(within(chip).getByTestId("attachment-image")).toHaveAttribute("src", CHAT_PATHS.attachment("s1", "at1"));

    // A message may carry only the image.
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(sent()).toHaveLength(1); });
    expect(sent()[0]?.body).toEqual({ text: "", attachments: ["at1"] });
    await waitFor(() => { expect(screen.queryByTestId("attachment")).toBeNull(); });
  });

  it("starts a new conversation for a dropped file, once, and sends the file with the words", async () => {
    answers.upload = () => created(attachment({ id: "at2", name: "notes.txt", mediaType: "text/plain", delivery: "path" }));
    open(null);
    const box = await screen.findByRole("textbox", { name: "Write a message" });
    // The conversation starts on the first agent the server offers.
    await waitFor(() => { expect(screen.getByTestId("chat-seat")).toHaveAccessibleName(/Claude Code/); });
    const notes = new File(["the notes"], "notes.txt", { type: "text/plain" });
    fireEvent.drop(screen.getByTestId("chat-composer"), { dataTransfer: { files: [notes], types: ["Files"] } });

    expect(await screen.findByText("Goes as a path the agent reads")).toBeInTheDocument();
    await userEvent.type(box, "Read these{Enter}");
    await waitFor(() => { expect(sent()).toHaveLength(1); });
    expect(calls.map((call) => `${call.method} ${call.url}`)).toEqual([
      `POST ${CHAT_PATHS.sessions}`,
      `POST ${CHAT_PATHS.attachments("s9")}?name=notes.txt`,
      `POST ${CHAT_PATHS.messages("s9")}`,
    ]);
    expect(calls[1]?.contentType).toBe("text/plain");
    expect(sent()[0]?.body).toEqual({ text: "Read these", attachments: ["at2"] });
  });

  it("marks what the person typed as theirs, so that their yes can sign a decision", async () => {
    open();
    await userEvent.type(await screen.findByRole("textbox", { name: "Write a message" }), "yes{Enter}");
    await waitFor(() => { expect(sent()).toHaveLength(1); });
    expect(sent()[0]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");
  });

  it("opens a conversation whose project is off the list, says so, and offers none of its records", async () => {
    listed = [];
    open();
    expect(await screen.findByTestId("chat-project-note")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Write a message" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Attach a record" })).toBeNull();
  });

  it("says that the folder of a conversation's project is not there, and offers none of its records", async () => {
    listed = [{ id: "p1", name: "harbor", path: "/work/harbor", state: "missing" }];
    open();
    expect(await screen.findByTestId("chat-project-note")).toHaveTextContent("/work/harbor");
    expect(screen.getByRole("textbox", { name: "Write a message" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Attach a record" })).toBeNull();
  });

  it("attaches a shift's receipt from the record menu by its kind and path, and sends it", async () => {
    answers.upload = () => created(attachment({ id: "at3", kind: "record", record: "receipt", name: "3-export.md", mediaType: "text/markdown", path: RECEIPT_PATH, delivery: "path" }));
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Attach a record" }));
    const receipts = await screen.findByRole("group", { name: "Receipts" });
    await userEvent.click(await within(receipts).findByRole("menuitem", { name: "Export notes: 3. Export the notes" }));

    await waitFor(() => { expect(calls).toHaveLength(1); });
    expect(calls[0]).toMatchObject({ method: "POST", url: CHAT_PATHS.attachments("s1"), body: { record: "receipt", path: RECEIPT_PATH, name: "Export notes: 3. Export the notes" } });
    expect(await screen.findByText("Goes as a path the agent reads")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(sent()).toHaveLength(1); });
    expect(sent()[0]?.body).toEqual({ text: "", attachments: ["at3"] });
  });

  it("names the person's limit on a file past it, and sends nothing until it is taken off", async () => {
    answers.upload = () =>
      Response.json(
        { error: ERROR_CODES.attachmentsRefused, attachments: [attachment({ id: "", name: "film.mov", mediaType: "video/quicktime", bytes: 90_000_000, delivery: null, refusal: { code: "person-limit", limit: 25_000_000 } })] },
        { status: HTTP_STATUS.payloadTooLarge },
      );
    open();
    const box = await screen.findByRole("textbox", { name: "Write a message" });
    fireEvent.paste(box, { clipboardData: { files: [new File(["film"], "film.mov", { type: "video/quicktime" })], getData: () => "" } });
    expect(await screen.findByText("Larger than your limit of 25 MB")).toBeInTheDocument();
    await userEvent.type(box, "Watch this{Enter}");
    expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
    expect(sent()).toEqual([]);

    // The server kept nothing, so taking it off asks nothing of it, and the words can go.
    await userEvent.click(screen.getByRole("button", { name: "Remove film.mov" }));
    expect(screen.queryByTestId("attachment")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(sent()).toHaveLength(1); });
    expect(sent()[0]?.body).toEqual({ text: "Watch this" });
    expect(calls.some((call) => call.method === "DELETE")).toBe(false);
  });

  it("keeps the words and the attachments when the message is refused, marks the missing file, and takes it off on the server", async () => {
    answers.send = () =>
      Response.json({ error: ERROR_CODES.attachmentsRefused, attachments: [attachment({ present: false, delivery: null, refusal: { code: "missing", limit: null } })] }, { status: HTTP_STATUS.conflict });
    open();
    const box = await screen.findByRole("textbox", { name: "Write a message" });
    fireEvent.paste(box, { clipboardData: { files: [new File(["png"], "shot.png", { type: "image/png" })], getData: () => "" } });
    await screen.findByText("Goes as an image");
    await userEvent.type(box, "Look{Enter}");

    expect(await screen.findByText("The file is gone")).toBeInTheDocument();
    expect(box).toHaveValue("Look");
    expect(screen.getByTestId("attachment")).toHaveAttribute("data-problem", "true");
    await userEvent.click(screen.getByRole("button", { name: "Remove shot.png" }));
    await waitFor(() => { expect(screen.queryByTestId("attachment")).toBeNull(); });
    expect(calls.at(-1)).toMatchObject({ method: "DELETE", url: CHAT_PATHS.attachment("s1", "at1") });
    expect(box).toHaveValue("Look");
  });

  it("takes a file off that the server no longer keeps, so the message can go", async () => {
    open();
    const box = await screen.findByRole("textbox", { name: "Write a message" });
    fireEvent.paste(box, { clipboardData: { files: [new File(["png"], "shot.png", { type: "image/png" })], getData: () => "" } });
    await screen.findByText("Goes as an image");
    const answer = globalThis.fetch;
    vi.stubGlobal("fetch", (...asked: Parameters<typeof fetch>) => (asked[1]?.method === "DELETE" ? Promise.resolve(Response.json({ error: ERROR_CODES.notFound }, { status: HTTP_STATUS.notFound })) : answer(...asked)));
    await userEvent.click(screen.getByRole("button", { name: "Remove shot.png" }));
    await waitFor(() => { expect(screen.queryByTestId("attachment")).toBeNull(); });
  });
});
