import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { ChatEvent, PendingAsk, SessionDetail } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { DEFAULT_VOICE } from "@contracts/settings";
import type { FoundSkill } from "@contracts/skills";
import { SKILL_PATHS } from "@contracts/skills";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const AT = "2026-12-26T10:00:00Z";
const BRAINSTORM = { source: "nightshift", key: "brainstorm" };
const ASK_FIRST = { source: "personal", key: "ask-first" };
const PLAN = "# Sync button\n\n1. Add the button";

const listed = (ref: { source: string; key: string }, description: string) => ({ ...ref, description, folder: `/skills/${ref.key}`, origin: null });
const found = (key: string, over: Partial<FoundSkill> = {}): FoundSkill => ({ folder: `/home/.claude/skills/${key}`, key, description: `What ${key} does.`, host: "claude", taken: false, ...over });

let session: SessionDetail["session"];
let pending: readonly PendingAsk[];
let events: readonly ChatEvent[];
let skills: ReturnType<typeof listed>[];
let hasPlanMode: boolean;
let sent: StubRequest[];
let onImport: (request: StubRequest) => Response;

const detail = (): SessionDetail => ({
  session,
  entries: [],
  pending,
  events: [...events, { kind: "message", role: "assistant", text: "Ready." } as const].map((event, index) => ({ seq: index + 1, turn: 1, at: AT, event })),
  lastSeq: events.length + 1,
  turn: 1,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
});

const open = async (sessionId: string | null = "s1") => {
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId={sessionId} place="page" purpose="plan" projectId="p1" />
    </MemoryRouter>,
  );
  await userEvent.click(await screen.findByTestId("chat-planning"));
  return screen.findByTestId("chat-planning-menu");
};

/** The bodies of the changes sent to the conversation. */
const changes = () => sent.filter(({ method }) => method === "PATCH").map(({ body }) => body);

beforeEach(() => {
  session = { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "plan", projectId: "p1", shiftId: null, title: "Plan a button", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt: AT, character: { character: null, from: null } };
  pending = [];
  events = [];
  skills = [listed(ASK_FIRST, "Ask before planning."), listed(BRAINSTORM, "Work an idea out.")];
  hasPlanMode = true;
  sent = [];
  onImport = () => {
    skills = [...skills, listed({ source: "personal", key: "ideas" }, "What ideas does.")];
    return Response.json({ skill: { ...listed({ source: "personal", key: "ideas" }, "What ideas does."), instructions: "Ask." }, leftOut: [] }, { status: HTTP_STATUS.created });
  };
  stubFetch((request) => {
    const { url, method, body } = request;
    if (method !== "GET") {
      sent.push(request);
      if (url === SKILL_PATHS.import) return onImport(request);
      if (method === "PATCH") session = { ...session, ...(body as Partial<typeof session>) };
      if (url === CHAT_PATHS.sessions) return Response.json(session);
      return method === "PATCH" ? Response.json(session) : Response.json({ accepted: true, queued: false }, { status: HTTP_STATUS.accepted });
    }
    if (url === CHAT_PATHS.sessions) return Response.json({ hosts: ["claude"], sessions: [] });
    if (url === API_PATHS.projects) return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
    if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
    if (url === "/api/agents/claude") {
      const claude = agentOf("claude", [], { title: "Claude Code" });
      return Response.json({ ...claude, capabilities: { ...claude.capabilities, chatPlanMode: hasPlanMode } });
    }
    if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE }, hasOwnBackground: false });
    if (url.startsWith(SKILL_PATHS.found)) return Response.json({ found: [found("ideas"), found("ask-first", { taken: true })], problems: [] });
    if (url === SKILL_PATHS.skills) {
      const source = (id: string, kind: string) => ({ id, name: "Nightshift", kind, path: "/skills", state: "ready", problem: null });
      return Response.json({ sources: [source("personal", "personal"), source("nightshift", "shipped")], skills, problems: [] });
    }
    return Response.json(detail());
  });
});

afterEach(() => vi.unstubAllGlobals());

describe("how a planning conversation plans", () => {
  it("turns brainstorming on for the conversation, and off again beside its other skills", async () => {
    session = { ...session, skills: [ASK_FIRST] };
    const menu = await open();
    await userEvent.click(await within(menu).findByRole("switch", { name: /^Brainstorm first/ }));
    await waitFor(() => { expect(changes()).toEqual([{ skills: [ASK_FIRST, BRAINSTORM] }]); });
    const on = within(menu).getByRole("switch", { name: /^Brainstorm first/ });
    await waitFor(() => { expect(on).toBeChecked(); expect(on).toBeEnabled(); });
    expect(screen.getByTestId("chat-planning")).toHaveAccessibleName("How it plans: brainstorm, ask-first");
    await userEvent.click(on);
    await waitFor(() => { expect(changes()).toHaveLength(2); });
    expect(changes()[1]).toEqual({ skills: [ASK_FIRST] });
  });

  it("turns the agent's own plan mode on as the person's own click", async () => {
    const menu = await open();
    const planMode = await within(menu).findByRole("switch", { name: /^Plan mode/ });
    await waitFor(() => { expect(planMode).toBeEnabled(); });
    expect(within(menu).getByText("Claude Code only reads and thinks, and changes nothing until you accept its plan.")).toBeInTheDocument();
    await userEvent.click(planMode);
    await waitFor(() => { expect(changes()).toEqual([{ planMode: true }]); });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).not.toBeNull();
  });

  it("offers no plan mode where the agent has none", async () => {
    hasPlanMode = false;
    const menu = await open();
    expect(await within(menu).findByText("Claude Code has no plan mode the app can turn on.")).toBeInTheDocument();
    expect(within(menu).getByRole("switch", { name: /^Plan mode/ })).toBeDisabled();
  });

  it("starts a new conversation with what was chosen before its first message", async () => {
    const menu = await open(null);
    const planMode = await within(menu).findByRole("switch", { name: /^Plan mode/ });
    await waitFor(() => { expect(planMode).toBeEnabled(); });
    await userEvent.click(planMode);
    await userEvent.click(within(menu).getByRole("switch", { name: /^Brainstorm first/ }));
    await userEvent.keyboard("{Escape}");
    await userEvent.type(screen.getByRole("textbox", { name: "Write a message" }), "a sync button{Enter}");
    await waitFor(() => { expect(sent.map(({ url }) => url)).toContain(CHAT_PATHS.messages("s1")); });
    expect(sent[0]?.body).toMatchObject({ purpose: "plan", projectId: "p1", planMode: true, skills: [BRAINSTORM] });
  });

  it("says a chosen skill that is gone is not given to the agent, and takes it off", async () => {
    session = { ...session, skills: [{ source: "team", key: "gone" }] };
    const menu = await open();
    expect(await within(menu).findByText("It is not there any more, so the agent is not given it. Take it off, or put it back.")).toBeInTheDocument();
    await userEvent.click(within(menu).getByRole("button", { name: "Take the skill gone off" }));
    await waitFor(() => { expect(changes()).toEqual([{ skills: [] }]); });
  });
});

describe("importing a skill while planning", () => {
  const openImport = async () => {
    const menu = await open();
    await userEvent.click(within(menu).getByRole("button", { name: "Import…" }));
    return screen.findByTestId("import-skill");
  };

  it("copies a skill an agent already has and uses it in this conversation at once", async () => {
    const dialog = await openImport();
    await userEvent.click(await within(dialog).findByRole("button", { name: "Import ideas" }));
    await waitFor(() => { expect(changes()).toEqual([{ skills: [{ source: "personal", key: "ideas" }] }]); });
    expect(sent[0]).toMatchObject({ url: SKILL_PATHS.import, body: { folder: "/home/.claude/skills/ideas" } });
    await waitFor(() => { expect(screen.queryByTestId("import-skill")).toBeNull(); });
  });

  it("asks for another name before it copies one whose name is taken", async () => {
    const dialog = await openImport();
    await userEvent.click(await within(dialog).findByRole("button", { name: "Import ask-first" }));
    expect(sent).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Short name of your copy" }), "Not A Key{Enter}");
    expect(sent).toEqual([]);
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Short name of your copy" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Short name of your copy" }), "ask-later{Enter}");
    await waitFor(() => { expect(sent[0]?.body).toEqual({ folder: "/home/.claude/skills/ask-first", as: "ask-later" }); });
  });

  it("takes a SKILL.md on its own, says why one is refused, and names what was left out", async () => {
    const text = "---\nname: ideas\ndescription: Ask.\n---\nAsk.";
    onImport = () => Response.json({ error: ERROR_CODES.skillNameNeeded, detail: "taken" }, { status: HTTP_STATUS.conflict });
    const dialog = await openImport();
    const input = document.querySelector<HTMLInputElement>("input[type=file][accept*='.md']");
    if (input === null) throw new Error("there is no way to pick a file");
    await userEvent.upload(input, new File([text], "SKILL.md", { type: "text/markdown" }));
    expect(await within(dialog).findByText(/This skill needs another short name/)).toBeInTheDocument();
    onImport = () => Response.json({ skill: { ...listed({ source: "personal", key: "ideas-2" }, "Ask."), instructions: "Ask." }, leftOut: ["out.txt"] }, { status: HTTP_STATUS.created });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Short name of your copy" }), "ideas-2{Enter}");
    expect(await within(dialog).findByTestId("import-left-out")).toHaveTextContent("out.txt");
    expect(sent.filter(({ url }) => url === SKILL_PATHS.import).map(({ body }) => body)).toEqual([{ text }, { text, as: "ideas-2" }]);
  });
});

describe("a plan the agent puts to the person", () => {
  beforeEach(() => { pending = [{ requestId: "r1", tool: "ExitPlanMode", input: { plan: PLAN }, questions: null, plan: PLAN }]; });

  const card = async () => {
    renderWithProviders(<MemoryRouter><ChatView sessionId="s1" place="page" /></MemoryRouter>);
    return screen.findByTestId("chat-plan");
  };

  it("is read as a plan and accepted", async () => {
    const shown = await card();
    expect(within(shown).getByRole("heading", { name: "Sync button" })).toBeInTheDocument();
    await userEvent.click(within(shown).getByRole("button", { name: "Accept the plan" }));
    await waitFor(() => { expect(sent[0]?.body).toEqual({ requestId: "r1", decision: "allow" }); });
  });

  it("goes back with what to change, and is not accepted with words still unsent", async () => {
    const shown = await card();
    await userEvent.click(within(shown).getByRole("button", { name: "Ask for changes" }));
    expect(sent).toEqual([]);
    expect(within(shown).getByRole("textbox", { name: "What should change?" })).toHaveFocus();
    await userEvent.keyboard("Smaller button");
    expect(within(shown).getByRole("button", { name: "Accept the plan" })).toBeDisabled();
    await userEvent.click(within(shown).getByRole("button", { name: "Send the changes" }));
    await waitFor(() => { expect(sent[0]?.body).toEqual({ requestId: "r1", decision: "deny", message: "Smaller button" }); });
  });

  it("stays in the thread once accepted, with how the agent goes on from there", async () => {
    pending = [];
    events = [{ kind: "planning", planMode: true, skills: [BRAINSTORM] }, { kind: "plan-accepted", plan: PLAN }, { kind: "planning", planMode: false, skills: [BRAINSTORM] }];
    renderWithProviders(<MemoryRouter><ChatView sessionId="s1" place="page" /></MemoryRouter>);
    expect(await screen.findByText("In plan mode from here, working with: brainstorm")).toBeInTheDocument();
    expect(screen.getByText("You accepted this plan")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Sync button" })).toBeInTheDocument();
    expect(screen.getByText("Working from here with: brainstorm")).toBeInTheDocument();
  });
});
