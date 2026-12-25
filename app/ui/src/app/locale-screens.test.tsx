import type { ReactNode } from "react";
import type { ShiftDetail } from "@contracts/shifts";
import { ITEM_STATES, MESSAGE_SENDERS, SHIFT_PLACES, AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { AgentsPage } from "@features/agents/AgentsPage";
import { SessionPage, SessionWindow, SessionsPage } from "@features/chat/SessionsPage";
import { DecisionsPage } from "@features/decisions/DecisionsPage";
import { UsagePage } from "@features/usage/UsagePage";
import { PlanPage } from "@features/plans/PlanPage";
import { ProjectsPage } from "@features/projects/ProjectsPage";
import { ShiftPage } from "@features/shifts/ShiftPage";
import { SchedulesPage } from "@features/schedules/SchedulesPage";
import { SettingsPage } from "@features/settings/SettingsPage";
import { i18n } from "@core/i18n";
import { screen, waitFor } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { UP_TO_DATE } from "../../test/updates";
import { renderWithProviders } from "../../test/render";
import { stubFetch } from "../../test/fetch-stub";
import { Frame } from "./frame/Frame";
import { Preferences } from "./Preferences";
import { ProjectPage } from "./project/ProjectPage";
import { DEFAULT_VOICE } from "@contracts/settings";
import { agentOf, overviewOf } from "../../test/agents";
import { NO_ROLES, NO_WORK, NOTHING_LACKS } from "../../test/plans";

const EASTERN_ARABIC_DIGITS = /[٠-٩۰-۹]/;
const LANGUAGES = ["ar", "zh", "ja", "hi", "ru"] as const;
const words = import.meta.glob<Record<string, unknown>>("../locales/*/*.json", { eager: true, import: "default" });

const word = (language: string, namespace: string, key: string): string => {
  const file = words[`../locales/${language}/${namespace}.json`];
  if (file === undefined) throw new Error(`no words for ${language}/${namespace}`);
  const value = key.split(".").reduce<unknown>((node, part) => {
    if (typeof node !== "object" || node === null) return undefined;
    return (node as Record<string, unknown>)[part];
  }, file);
  if (typeof value !== "string") throw new Error(`${language}/${namespace} has no ${key}`);
  return value;
};

const TOTALS = { workingSeconds: null, pausedSeconds: null, pauses: [], input: null, cacheWrite: null, cacheRead: null, output: null, reasoning: null };
const USAGE = { total: TOTALS, byProject: [{ projectId: "p1", name: "harbor", totals: TOTALS }], byShift: [], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] };
const SEAT = { host: "claude", model: "", effort: "" };
const SHIFT: ShiftDetail = {
  id: "tidy-logs",
  place: SHIFT_PLACES.live,
  archive: null,
  filedOn: null,
  role: AGENT_ROLES.coordinator,
  number: null,
  parentId: null,
  itemId: null,
  state: SHIFT_STATES.armed,
  title: "Tidy the logs",
  open: 1,
  ticked: 1,
  stopped: 0,
  closed: 0,
  openItemId: "r0un",
  tokens: { input: 500, cacheWrite: 0, cacheRead: 0, output: 200, reasoning: 0 },
  models: [{ host: "claude", model: "opus" }],
  time: { workingSeconds: 1800, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null, carried: [],
  items: [
    { number: 1, id: "t1dy", title: "Drop empty log lines.", state: ITEM_STATES.ticked, closing: null, receiptId: null, criteria: [], builder: null },
    { number: 2, id: "r0un", title: "Leave a note.", state: ITEM_STATES.open, closing: null, receiptId: null, criteria: [], builder: null },
  ],
  receipts: [],
  evidence: [],
  snags: null,
  messages: {
    path: "messages.md",
    messages: [{ from: MESSAGE_SENDERS.owner, time: "2026-12-01 22:10:00 (UTC+04:00)", text: "Leave the blank lines out." }],
  },
  shiftLog: null,
  agents: [],
  checks: [], checking: null,
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  competitions: [],
  waitingChanges: [],
};

const payload = (url: string, language: string): unknown => {
  const path = url.split("?")[0] ?? url;
  if (path === "/api/settings") {
    return { settings: { theme: "system", language, dock: { side: "bottom", visibility: "shown" }, background: "none", assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, voice: DEFAULT_VOICE }, hasOwnBackground: false };
  }
  if (path === "/api/projects") return { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] };
  if (path === "/api/projects/overview") return { projects: [{ projectId: "p1", running: [], openDecisions: { total: 2, link: "/projects/p1?tab=decisions" }, openFindings: { total: 1, link: "/projects/p1?tab=findings" }, draftsWaiting: { drafts: 1, ideas: 0, orders: 0, link: "/projects/p1?tab=drafts" }, plansWaiting: [], lastShift: null }], unreadable: [] };
  if (path === "/api/plugin") return { installed: true, source: "environment", root: "/p", version: "0.53.0" };
  if (path === "/api/agents") return overviewOf(["claude"]);
  if (path === "/api/agents/claude") return agentOf("claude", ["opus"]);
  if (path === "/api/usage") return USAGE;
  if (path.endsWith("/history")) return { projectId: "p1", name: "harbor", entries: [], summaries: [], condensed: null, subjects: [], usage: USAGE };
  if (path.endsWith("/shifts/tidy-logs")) return SHIFT;
  if (path.endsWith("/shifts/tidy-logs/timeline")) return { projectId: "p1", shiftId: "tidy-logs", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [] };
  if (path.endsWith("/shifts")) return { projectId: "p1", shifts: [] };
  if (path.endsWith("/plans/tidy")) return { plan: { key: "tidy", path: ".nightshift/staging/plans/tidy.md", name: "Tidy", contract: "Do the work.", gates: [], roles: NO_ROLES, items: [], record: null, ...NOTHING_LACKS } };
  if (path.endsWith("/plans/tidy/agents")) return { agents: [], misread: [] };
  if (path.endsWith("/plans/tidy/work")) return { work: NO_WORK };
  if (path.endsWith("/plans")) return { plans: [] };
  if (path.endsWith("/decisions")) return { decisions: [] };
  if (path.endsWith("/drafts")) return { drafts: [], orders: [], ordersPath: "" };
  if (path.endsWith("/findings")) return { findings: [] };
  if (path.endsWith("/labels")) return { priorities: [], tags: [] };
  if (path.endsWith("/contract-templates")) return { contracts: [], items: [] };
  if (path.endsWith("/agent-defaults")) return { agents: { coordinator: SEAT, builder: SEAT, reviewer: SEAT } };
  if (path === "/api/schedules") return { schedules: [], problems: [], runsOnlyWhileAppIsOpen: true };
  if (path.endsWith("/chat/sessions/s1")) {
    return {
      session: { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Hello", state: "idle", createdAt: "2026-12-06T05:00:00Z", character: { character: null, from: null } },
      entries: [{ kind: "message", role: "person", host: null, at: "2026-12-06T05:00:00Z", text: "Hello" }],
      pending: [],
      events: [],
      lastSeq: 0,
      turn: 0,
      partial: "",
      thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
    };
  }
  if (path === "/api/chat/sessions") return { hosts: ["claude"], sessions: [] };
  if (path.endsWith("/diff")) return { diff: null, problem: null };
  if (path === "/api/updates") return UP_TO_DATE;
  return {};
};

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });

/** One screen: where it opens, and one of its own sentences that must not stay in English. */
const SCREENS: readonly {
  name: string;
  pattern: string;
  entry: string;
  element: ReactNode;
  namespace: string;
  key: string;
  english: string;
  role?: "button" | "link" | "textbox";
  digits?: boolean;
}[] = [
  { name: "projects", pattern: "/", entry: "/", element: <ProjectsPage />, namespace: "projects", key: "add.open", english: "Add a project", role: "button" },
  { name: "project shifts", pattern: "/projects/:projectId", entry: "/projects/p1", element: <ProjectPage />, namespace: "shifts", key: "empty", english: "No shift in this project yet. Start a plan and its shift shows here." },
  { name: "project plans", pattern: "/projects/:projectId", entry: "/projects/p1?tab=plans", element: <ProjectPage />, namespace: "plans", key: "empty", english: "No plans waiting in this project." },
  { name: "project drafts", pattern: "/projects/:projectId", entry: "/projects/p1?tab=drafts", element: <ProjectPage />, namespace: "drafts", key: "empty", english: "Nothing waits here. Write down work you know of, or an idea, so no shift loses it." },
  { name: "project decisions", pattern: "/projects/:projectId", entry: "/projects/p1?tab=decisions", element: <ProjectPage />, namespace: "decisions", key: "empty", english: "No decision is waiting. When a shift has a question only you can answer, it goes on with a default and leaves the question here." },
  { name: "project findings", pattern: "/projects/:projectId", entry: "/projects/p1?tab=findings", element: <ProjectPage />, namespace: "findings", key: "empty", english: "No finding is open. When a shift notices something it does not fix, it leaves it here for you." },
  { name: "project archive", pattern: "/projects/:projectId", entry: "/projects/p1?tab=archive", element: <ProjectPage />, namespace: "shifts", key: "archive.empty", english: "No shift is filed yet. A finished shift comes here once it is filed, with everything it recorded." },
  { name: "project history", pattern: "/projects/:projectId", entry: "/projects/p1?tab=history", element: <ProjectPage />, namespace: "history", key: "openArchive", english: "Open the Archive" },
  { name: "project usage", pattern: "/projects/:projectId", entry: "/projects/p1?tab=usage", element: <ProjectPage />, namespace: "usage", key: "nothingYet", english: "Nothing is recorded yet. Once a shift has run, this page shows how long its agents worked and how many tokens they used." },
  { name: "shift", pattern: "/projects/:projectId/shifts/:shiftId", entry: "/projects/p1/shifts/tidy-logs", element: <ShiftPage />, namespace: "shifts", key: "actions.stop", english: "Stop the shift", role: "button", digits: true },
  { name: "plan", pattern: "/projects/:projectId/plans/:planKey", entry: "/projects/p1/plans/tidy", element: <PlanPage />, namespace: "plans", key: "start.label", english: "Start this plan", role: "button" },
  { name: "decisions", pattern: "/decisions", entry: "/decisions", element: <DecisionsPage />, namespace: "decisions", key: "empty", english: "No decision is waiting. When a shift has a question only you can answer, it goes on with a default and leaves the question here." },
  { name: "usage", pattern: "/usage", entry: "/usage", element: <UsagePage />, namespace: "usage", key: "board.projects", english: "Working time by project" },
  { name: "agents", pattern: "/agents", entry: "/agents", element: <AgentsPage />, namespace: "agents", key: "table", english: "Agents" },
  { name: "schedules", pattern: "/schedules", entry: "/schedules", element: <SchedulesPage />, namespace: "schedules", key: "onlyWhileOpen", english: "Schedules run only while this app is running. A time that passes while it is closed is recorded as missed." },
  { name: "sessions", pattern: "/sessions", entry: "/sessions", element: <SessionsPage />, namespace: "chat", key: "noSessions", english: "No conversations yet." },
  { name: "session", pattern: "/sessions/:sessionId", entry: "/sessions/s1", element: <SessionPage />, namespace: "chat", key: "placeholder", english: "Write a message", role: "textbox" },
  { name: "session window", pattern: "/window/sessions/:sessionId", entry: "/window/sessions/s1", element: <SessionWindow />, namespace: "chat", key: "placeholder", english: "Write a message", role: "textbox" },
  { name: "settings", pattern: "/settings", entry: "/settings", element: <SettingsPage />, namespace: "settings", key: "theme.label", english: "Appearance" },
];

const open = (pattern: string, entry: string, element: ReactNode) => {
  const router = createMemoryRouter([{ path: pattern, element }], { initialEntries: [entry] });
  renderWithProviders(
    <Preferences>
      <RouterProvider router={router} />
    </Preferences>,
  );
};

describe.each(LANGUAGES)("%s", (language) => {
  beforeEach(() => {
    stubFetch(({ url }) => json(payload(url, language)));
  });

  afterEach(async () => {
    document.documentElement.lang = "en";
    document.documentElement.dir = "ltr";
    vi.unstubAllGlobals();
    await i18n.changeLanguage("en");
  });

  it.each(SCREENS)("$name opens without its English words", async (screenCase) => {
    open(screenCase.pattern, screenCase.entry, screenCase.element);
    const translated = word(language, screenCase.namespace, screenCase.key);
    expect(translated).not.toBe(screenCase.english);
    if (screenCase.role === undefined) {
      expect(await screen.findAllByText(translated)).not.toHaveLength(0);
      expect(screen.queryAllByText(screenCase.english)).toHaveLength(0);
    } else {
      expect(await screen.findByRole(screenCase.role, { name: translated })).toBeInTheDocument();
      expect(screen.queryByRole(screenCase.role, { name: screenCase.english })).not.toBeInTheDocument();
    }
    await waitFor(() => { expect(document.documentElement).toHaveAttribute("dir", language === "ar" ? "rtl" : "ltr"); });
    expect(document.documentElement).toHaveAttribute("lang", language);
    if (language === "ar" && screenCase.digits === true) {
      const text = document.body.textContent;
      expect(text).toMatch(/200/);
      expect(text).not.toMatch(EASTERN_ARABIC_DIGITS);
    }
  });

  it("puts the dock on the frame in this language", async () => {
    const router = createMemoryRouter([{ element: <Frame />, children: [{ path: "/", element: <ProjectsPage /> }] }], { initialEntries: ["/"] });
    renderWithProviders(
      <Preferences>
        <RouterProvider router={router} />
      </Preferences>,
    );
    const label = word(language, "common", "nav.projects");
    expect(await screen.findByRole("link", { name: label })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Projects" })).not.toBeInTheDocument();
    await waitFor(() => { expect(document.documentElement).toHaveAttribute("dir", language === "ar" ? "rtl" : "ltr"); });
  });
});
