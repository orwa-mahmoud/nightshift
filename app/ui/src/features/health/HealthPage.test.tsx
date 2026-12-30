import type { HealthFinding, ProjectHealth } from "@contracts/health";
import { leftToRight } from "@core/direction";
import { HEALTH_AREAS, HEALTH_LEVELS, HEALTH_STATES, REPAIR_OUTCOMES, type RepairResponse } from "@contracts/health";
import { LINE_SIDES } from "@contracts/templates";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { agentOf, overviewOf } from "../../../test/agents";
import { renderWithProviders } from "../../../test/render";
import { UP_TO_DATE } from "../../../test/updates";
import { commandOf, countsOf, findingsOf, worstOf } from "./health";
import { HealthPage } from "./HealthPage";
import { HealthPanel } from "./HealthPanel";

const finding = (over: Partial<HealthFinding>): HealthFinding => ({ level: HEALTH_LEVELS.works, area: HEALTH_AREAS.shifts, text: "shift is armed", words: { key: "armed", values: {} }, action: null, advice: null, fix: null, choices: [], ...over });

const HOOK = finding({
  level: HEALTH_LEVELS.broken,
  area: HEALTH_AREAS.hooks,
  text: "Claude Code has no Nightshift plugin installed, so nothing guards or records a shift it runs",
  words: { key: "pluginAbsent", values: { agent: "Claude Code" } },
  action: "install the Nightshift plugin into Claude Code, or update the copy it has, with ns repair hooks --host claude",
  advice: { key: "installPlugin", values: { agent: "Claude Code", host: "claude" } },
  fix: ["repair", "hooks", "--host", "claude"],
});
const INBOX = finding({
  level: HEALTH_LEVELS.attention,
  area: HEALTH_AREAS.records,
  text: "inbox/parking-lot.md line 4 is not a `- ` bullet, so Archive never files it: a note",
  words: { key: "inboxStray", values: { path: "inbox/parking-lot.md", line: "4", text: "a note" } },
  action: "rewrite each inbox entry Doctor names as one `- ` bullet, keeping its text; Doctor does not edit the inbox",
  advice: { key: "inboxStray", values: {} },
});

const HARBOR: ProjectHealth = {
  projectId: "p1",
  name: "harbor",
  state: HEALTH_STATES.read,
  // The hooks finding is about the computer, so each shift's report repeats it.
  reports: [
    { shift: "night", findings: [finding({}), INBOX, HOOK] },
    { shift: "day", findings: [finding({ text: "deadline=none", words: { key: "noDeadline", values: {} }, area: HEALTH_AREAS.deadline }), HOOK] },
  ],
  detail: null,
};
const FIXED: ProjectHealth = { ...HARBOR, reports: HARBOR.reports.map((report) => ({ ...report, findings: report.findings.map((one) => (one === HOOK ? finding({ area: HEALTH_AREAS.hooks, text: "Claude Code's Nightshift hooks are loaded", words: { key: "hooksOn", values: { agent: "Claude Code" } } }) : one)) })) };
const BARE: ProjectHealth = { projectId: "p2", name: "bare", state: HEALTH_STATES.notSetUp, reports: [], detail: null };
const LOST: ProjectHealth = { projectId: "p3", name: "lost", state: HEALTH_STATES.failed, reports: [], detail: "the layout table cannot be read" };

const REPORT = {
  url: "https://github.com/orwa-mahmoud/nightshift/issues/new?template=bug_report.yml&harness=Cursor&version=1.0.0&host-version=Cursor&environment=macOS&what-happened=failed&repro=steps",
  fields: { harness: "Cursor", version: "1.0.0", "host-version": "Cursor 1, the app", environment: "macOS with zsh", "what-happened": "A fix did not work.", repro: "Steps:\nRetry." },
  removed: [] as string[],
};

const REQUIRED = ["harness", "version", "host-version", "environment", "what-happened", "repro"] as const;

const serve = (repair: RepairResponse = { done: true, outcome: REPAIR_OUTCOMES.done, said: "ok hooks the plugin is installed for claude; its hooks read on", heldBy: null, health: FIXED }) => {
  const sent: { url: string; body: unknown }[] = [];
  // The project's health as the server holds it: what a repair leaves is what the next read finds.
  let harbor = HARBOR;
  stubFetch(({ url, method, body }) => {
    if (method === "POST") {
      sent.push({ url, body });
      if (url.endsWith("/problem-reports")) return Response.json(REPORT);
      harbor = repair.health;
      return Response.json(repair);
    }
    if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [HARBOR, BARE, LOST].map(({ projectId, name }) => ({ id: projectId, name, path: `/work/${name}`, state: "ready" })) });
    for (const health of [harbor, BARE, LOST]) if (url === `/api/projects/${health.projectId}/health`) return Response.json(health);
    return new Response(null, { status: 404 });
  });
  return sent;
};

/** Opens what is about the computer and gives its first finding. */
const computerFinding = async () => {
  fireEvent.click(await screen.findByRole("button", { name: /Agents on this computer/ }));
  const row = screen.getAllByTestId("health-finding").find((each) => each.getAttribute("data-area") === "hooks");
  if (row === undefined) throw new Error("the finding about the computer is missing");
  return within(row);
};

describe("the Health page", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("counts a project's findings, the broken first, and shows a computer-wide one once", () => {
    expect(findingsOf(HARBOR).map(({ finding: one }) => one.level)).toEqual([HEALTH_LEVELS.broken, HEALTH_LEVELS.attention, HEALTH_LEVELS.works, HEALTH_LEVELS.works]);
    // The computer-wide finding belongs to no shift; the project's own keep theirs.
    expect(findingsOf(HARBOR).map(({ shifts }) => shifts)).toEqual([[], ["night"], ["night"], ["day"]]);
    expect(countsOf(HARBOR)).toEqual({ works: 2, attention: 1, broken: 1 });
    expect(worstOf(HARBOR)).toBe(HEALTH_LEVELS.broken);
    expect(worstOf(FIXED)).toBe(HEALTH_LEVELS.attention);
    expect(commandOf(["repair", "record", "--file", ".nightshift/shifts/a shift/x.md"])).toBe("ns repair record --file '.nightshift/shifts/a shift/x.md'");
  });

  it("says how Nightshift and its agents stand, then one line for each project, the troubled first", async () => {
    const claude = agentOf("claude", [], { title: "Claude Code" });
    const agents = { claude, codex: agentOf("codex", [], { title: "Codex", signedIn: "no", connection: "none" }), cursor: agentOf("cursor", [], { title: "Cursor", installed: false }) };
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [BARE, HARBOR, LOST].map(({ projectId, name }) => ({ id: projectId, name, path: `/work/${name}`, state: "ready" })) });
      for (const health of [HARBOR, BARE, LOST]) if (url === `/api/projects/${health.projectId}/health`) return Response.json(health);
      if (url === "/api/agents") return Response.json(overviewOf(Object.keys(agents)));
      if (url === "/api/updates") return Response.json(UP_TO_DATE);
      for (const [host, agent] of Object.entries(agents)) if (url === `/api/agents/${host}`) return Response.json(agent);
      return new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <HealthPage />
      </MemoryRouter>,
    );
    await waitFor(() => { expect(screen.getAllByTestId("health-project")).toHaveLength(3); });
    // Harbor's own finding counts; the one about the computer's hooks is not the project's.
    expect(screen.getAllByTestId("health-project").map((line) => [line.getAttribute("data-project"), line.getAttribute("data-problems")])).toEqual([["p3", "0"], ["p1", "1"], ["p2", "0"]]);
    expect(screen.getByRole("link", { name: "harbor" })).toHaveAttribute("href", "/projects/p1?tab=health");
    expect(screen.queryByTestId("health-finding")).toBeNull();
    await waitFor(() => { expect(screen.getAllByTestId("health-agent").map((row) => [row.getAttribute("data-host"), row.getAttribute("data-problems")])).toEqual([["claude", ""], ["codex", "signedOut"]]); });
    expect(await screen.findByRole("button", { name: /Sign in to codex/i })).toBeInTheDocument();
    expect(screen.getByText("Not installed: cursor")).toBeInTheDocument();
  });

  it("keeps every other project when one could not be asked for, and does not call everything fine", async () => {
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [HARBOR, LOST].map(({ projectId, name }) => ({ id: projectId, name, path: `/work/${name}`, state: "ready" })) });
      if (url === "/api/projects/p1/health") return Response.json({ ...HARBOR, reports: [] });
      if (url === "/api/projects/p3/health") return Response.json({ error: "invalid-request" }, { status: 400 });
      if (url === "/api/agents") return Response.json(overviewOf([]));
      if (url === "/api/updates") return Response.json(UP_TO_DATE);
      return new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <HealthPage />
      </MemoryRouter>,
    );
    await waitFor(() => { expect(screen.getAllByTestId("health-project").map((line) => line.textContent)).toEqual(["lostCould not be read", "harborFine"]); });
    expect(screen.getByRole("link", { name: "lost" })).toHaveAttribute("href", "/projects/p3?tab=health");
    expect(screen.queryByTestId("health-calm")).toBeNull();
  });

  it("runs a broken hook's fix from its button, shows the command it runs, and then the findings as they stand", async () => {
    const sent = serve();
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    // The project's own findings stand first; what is about the computer waits in a fold.
    expect((await screen.findAllByTestId("health-finding"))[0]).toHaveAttribute("data-level", "attention");
    const hook = await computerFinding();
    expect(hook.getByText(/has no Nightshift plugin, so nothing guards/)).toBeInTheDocument();
    expect(hook.getByTestId("health-command")).toHaveTextContent("ns repair hooks --host claude");
    expect(sent).toEqual([]);
    fireEvent.click(await hook.findByRole("button", { name: "Fix it" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/repairs", body: { fix: ["repair", "hooks", "--host", "claude"] } }]); });
    const done = await screen.findByTestId("health-repair");
    expect(done).toHaveAttribute("data-done", "true");
    const details = within(done).getByTestId("command-details");
    expect(details).not.toHaveAttribute("open");
    expect(within(done).queryByRole("button", { name: "Ask an agent to fix it" })).toBeNull();
    fireEvent.click(within(details).getByText("Show details"));
    expect(done).toHaveTextContent("ok hooks the plugin is installed for claude");
    // The fix cleared it: nothing is broken any more.
    await waitFor(() => { expect(screen.getByTestId("health-counts")).toHaveTextContent("Broken · 0Needs attention · 1Works · 2"); });
    expect(screen.getAllByTestId("health-finding").map((row) => row.getAttribute("data-level"))).toEqual(["attention"]);
  });

  it("gives a record that may be of several shifts one button each, and leaves it when the person says so", async () => {
    const choices = ["night", "day"].map((shift) => ({ shift: `archive/${shift}`, fix: ["repair", "archive", "--file", "staging/records/x.md", "--shift", `archive/${shift}`] }));
    const unsure = finding({ level: HEALTH_LEVELS.attention, area: HEALTH_AREAS.records, text: "staging/records/x.md is not placed", words: { key: "olderUnsure", values: { record: { key: "olderRecord", values: { file: "staging/records/x.md" } }, why: { key: "stillOpen", values: {} }, choices: { all: [], or: false } } }, choices });
    // The record is the project's, so each shift's report repeats it.
    const health: ProjectHealth = { ...HARBOR, reports: ["night", "day"].map((shift) => ({ shift, findings: [unsure] })) };
    const sent: { url: string; body: unknown }[] = [];
    stubFetch(({ method, url, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        if (url.endsWith("/problem-reports")) return Response.json(REPORT);
        return Response.json({ done: true, outcome: REPAIR_OUTCOMES.done, heldBy: null, said: "ok archive filed", health });
      }
      return url === "/api/projects/p1/health" ? Response.json(health) : new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Leave it" }));
    expect(screen.queryByRole("button", { name: `File it with ${leftToRight("day")}` })).toBeNull();
    expect(sent).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Decide again" }));
    fireEvent.click(screen.getByRole("button", { name: `File it with ${leftToRight("day")}` }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/repairs", body: { fix: choices[1]?.fix } }]); });
  });

  it("shows once, with the difference, a template of the project whose built-in version has changed", async () => {
    const fix = ["templates", "--seen", "--setting", "archive.historyTemplatePath"];
    const changed = finding({
      level: HEALTH_LEVELS.attention,
      area: HEALTH_AREAS.templates,
      text: "history clean-up rules: the built-in version has changed",
      words: { key: "templateChanged", values: { what: { key: "historyRules", values: {} }, path: "docs/history.md", version: "0.62.1" } },
      fix,
      difference: [{ side: LINE_SIDES.builtIn, text: "- every question;" }],
    });
    // The template is the project's, so each shift's report repeats it.
    const health: ProjectHealth = { ...HARBOR, reports: ["night", "day"].map((shift) => ({ shift, findings: [changed] })) };
    const sent: unknown[] = [];
    stubFetch(({ method, url, body }) => {
      if (method === "POST") {
        sent.push(body);
        if (url.endsWith("/problem-reports")) return Response.json(REPORT);
        return Response.json({ done: true, outcome: REPAIR_OUTCOMES.done, heldBy: null, said: "current", health });
      }
      return url === "/api/projects/p1/health" ? Response.json(health) : new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    const row = within(await screen.findByTestId("health-finding"));
    fireEvent.click(row.getByRole("button", { name: "How the two differ" }));
    expect(row.getByText("- every question;")).toBeInTheDocument();
    fireEvent.click(row.getByRole("button", { name: "I have compared them" }));
    await waitFor(() => { expect(sent).toEqual([{ fix }]); });
  });

  it("says in the app's words that an open file kept a shift from the archive, and which program has it", async () => {
    serve({ done: false, outcome: REPAIR_OUTCOMES.failed, said: "held-by Word\narchive-receipts: not archived", heldBy: "Word", health: HARBOR });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    fireEvent.click(await (await computerFinding()).findByRole("button", { name: "Fix it" }));
    const said = await screen.findByTestId("health-repair");
    expect(said).toHaveTextContent("is open in Word");
    expect(within(said).getByTestId("command-details")).toHaveAttribute("open");
    expect(within(said).getByRole("button", { name: "Ask an agent to fix it" })).toBeInTheDocument();
  });

  it("says what a fix that did not finish said, and keeps the findings", async () => {
    serve({ done: false, outcome: REPAIR_OUTCOMES.refused, heldBy: null, said: "refuse archive of night is not resumed: its shift is armed", health: HARBOR });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    fireEvent.click(await (await computerFinding()).findByRole("button", { name: "Fix it" }));
    const said = await screen.findByTestId("health-repair");
    expect(said).toHaveAttribute("data-done", "false");
    expect(said).toHaveTextContent("The fix would not run.");
    expect(within(said).getByLabelText("What the command said")).toHaveTextContent("refuse archive of night is not resumed: its shift is armed");
    expect(within(said).getByTestId("command-details")).toHaveAttribute("open");
    expect(within(said).getByRole("button", { name: "Ask an agent to fix it" })).toBeInTheDocument();
    expect(screen.getAllByTestId("health-finding")).toHaveLength(2);
  });

  it("opens a conversation whose first message holds the finding, the command and what it said", async () => {
    const posted: { url: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posted.push({ url, body });
        if (url === "/api/projects/p1/repairs") return Response.json({ done: false, outcome: REPAIR_OUTCOMES.refused, heldBy: null, said: "refuse archive of night is not resumed: its shift is armed", health: HARBOR });
        if (url === "/api/projects/p1/problem-reports") return Response.json(REPORT);
        if (url === "/api/chat/sessions") return Response.json({ id: "s1" });
        if (url === "/api/chat/sessions/s1/messages") return Response.json({ accepted: true });
      }
      if (url === "/api/projects/p1/health") return Response.json(HARBOR);
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/chat/sessions") return Response.json({ sessions: [] });
      return new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    fireEvent.click(await (await computerFinding()).findByRole("button", { name: "Fix it" }));
    await screen.findByRole("link", { name: "Report this problem" });
    fireEvent.click(await screen.findByRole("button", { name: "Ask an agent to fix it" }));
    await waitFor(() => {
      expect(posted.map(({ url }) => url)).toEqual(["/api/projects/p1/repairs", "/api/projects/p1/problem-reports", "/api/chat/sessions", "/api/chat/sessions/s1/messages"]);
    });
    expect(posted[2]?.body).toEqual({ host: "claude", purpose: "assistant", projectId: "p1" });
    const text = (posted[3]?.body as { text: string }).text;
    expect(text).toContain("has no Nightshift plugin, so nothing guards");
    expect(text).toContain("ns repair hooks --host claude");
    expect(text).toContain("refuse archive of night is not resumed: its shift is armed");
    expect(text).toContain("problem.report");
  });

  it("opens the bug form from a failed fix, with every required field in the link", async () => {
    serve({ done: false, outcome: REPAIR_OUTCOMES.refused, heldBy: null, said: "refuse archive of night is not resumed: its shift is armed", health: HARBOR });
    renderWithProviders(
      <MemoryRouter>
        <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
      </MemoryRouter>,
    );
    fireEvent.click(await (await computerFinding()).findByRole("button", { name: "Fix it" }));
    const link = await screen.findByRole("link", { name: "Report this problem" });
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noreferrer");
    const href = link.getAttribute("href") ?? "";
    expect(href).toContain("/issues/new");
    expect(href).toContain("template=bug_report.yml");
    for (const id of REQUIRED) expect(href).toContain(`${id}=`);
  });
});
