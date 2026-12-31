import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { RuleSetting, RuleSettingChange, RuleSettingsResponse } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { type ExtraHistoryRules, HISTORY_RULES_ACTIONS, HISTORY_RULES_SOURCES, type HistoryRules, type HistoryRulesChange, type HistoryRulesCopy, LINE_SIDES, TEMPLATE_STANDINGS } from "@contracts/templates";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_CATALOGS, stubFetch } from "../../../test/fetch-stub";
import { fill } from "../../../test/fill";
import { renderWithProviders } from "../../../test/render";
import { ruleSetting, settingsAnswer } from "../../../test/rule-settings";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { RuleSettings } from "./RuleSettings";
import { PROJECT_SETTINGS } from "./rules";
import { openSearch } from "../../../test/open-search";

const PROJECTS: ProjectsResponse = { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", records: "notes/night", state: "ready" }] };
/** Serves the project list, and the settings of these names for any other read. */
const serve = (settings: readonly string[]) => stubFetch(({ url }) => Response.json(url === API_PATHS.projects ? PROJECTS : settingsAnswer(settings.map((name) => ruleSetting(name)))));
const names = () => screen.queryAllByTestId("rule-setting").map((row) => row.dataset.name);

describe("the search of a plan's settings", () => {
  beforeEach(() => {
    serve(["shift.commit", "archive.auto"]);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("shows what is typed before the settings are drawn again, then finds them", async () => {
    renderWithProviders(<RuleSettings projectId="p1" place={{ kind: "plan", planKey: "evening" }} />);
    const field = await openSearch("Find a setting");
    expect(names()).toEqual(["shift.commit", "archive.auto"]);
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", false);
    fill(field, "archive.auto");
    await Promise.resolve();
    expect(field.value).toBe("archive.auto");
    expect(names()).toEqual(["shift.commit", "archive.auto"]);
    await waitFor(() => { expect(names()).toEqual(["archive.auto"]); });
  });

  it("opens at the setting a link names, and shows the rest once the search is cleared", async () => {
    renderWithProviders(<RuleSettings projectId="p1" place={{ kind: "plan", planKey: "evening" }} opensAt="archive.auto" />);
    const field = await screen.findByRole<HTMLInputElement>("textbox", { name: "Find a setting" });
    expect(names()).toEqual(["archive.auto"]);
    fireEvent.change(field, { target: { value: "" } });
    await waitFor(() => { expect(names()).toEqual(["shift.commit", "archive.auto"]); });
  });
});

/** Serves the settings `answer` gives for now, and records each change sent; `refuse` answers a change with why it is not taken. */
const serveChanges = (answer: () => RuleSettingsResponse, onChange: (change: RuleSettingChange) => void = () => undefined, refuse?: string) => {
  const sent: RuleSettingChange[] = [];
  stubFetch(({ url, method, body }) => {
    if (url === API_PATHS.projects) return Response.json(PROJECTS);
    if (url.endsWith("/catalogs")) return Response.json(NO_CATALOGS);
    if (method === "POST") {
      sent.push(body as RuleSettingChange);
      if (refuse !== undefined) return Response.json({ error: ERROR_CODES.nsRefused, detail: refuse }, { status: HTTP_STATUS.conflict });
      onChange(body as RuleSettingChange);
    }
    return Response.json(answer());
  });
  return sent;
};

const ON = "strict";
const checks = (value: string): RuleSetting => ruleSetting("shift.verificationProfile", { kind: "choice", choices: [ON, "custom"], value, builtIn: ON });
/** How often the checks run, which counts only while a cadence of one's own is chosen. */
const cadence = (value: string, chosen: string): RuleSetting =>
  ruleSetting("shift.verificationEvery", { kind: "text", value, builtIn: "", needs: [{ name: "shift.verificationProfile", values: ["custom"], except: false }], counts: chosen === "custom" });

describe("the settings of one place", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("puts a plan's profile first, then what was changed on the plan, and leaves one changed now where it stands", async () => {
    let commit = ruleSetting("shift.commit");
    const answer = () => settingsAnswer([commit, ruleSetting("shift.push", { value: false, source: "own", differs: true }), ruleSetting("plan.profile", { kind: "text", value: "house", source: "own" })]);
    serveChanges(answer, () => { commit = ruleSetting("shift.commit", { value: false, source: "own", differs: true }); });
    renderWithProviders(<RuleSettings projectId="p1" place={{ kind: "plan", planKey: "evening" }} />);
    await waitFor(() => { expect(names()).toEqual(["plan.profile", "shift.push", "shift.commit"]); });
    expect(screen.getByRole("heading", { name: "Changed on this plan" })).toBeVisible();
    fireEvent.click(screen.getByRole("switch", { name: "Commit the work" }));
    await waitFor(() => { expect(screen.getByRole("switch", { name: "Commit the work" })).not.toBeChecked(); });
    expect(names()).toEqual(["plan.profile", "shift.push", "shift.commit"]);
  });

  it("shows the first ones, a setting only while the choice it counts with is made, and the rest in their groups", async () => {
    let chosen = ON;
    const answer = () => settingsAnswer([ruleSetting("shift.commit"), cadence("", chosen), checks(chosen), ruleSetting("archive.auto")], { first: ["shift.verificationProfile", "shift.commit"] });
    const sent = serveChanges(answer, (change) => { if ("value" in change && typeof change.value === "string") chosen = change.value; });
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    await screen.findByTestId("rule-settings");
    expect(names()).toEqual(["shift.verificationProfile", "shift.commit"]);

    fireEvent.click(screen.getByRole("combobox", { name: "When the checks run" }));
    fireEvent.click(await screen.findByRole("option", { name: "Your own cadence" }));
    await waitFor(() => { expect(names()).toEqual(["shift.verificationProfile", "shift.verificationEvery", "shift.commit"]); });
    expect(sent).toEqual([{ name: "shift.verificationProfile", value: "custom" }]);

    fireEvent.click(await screen.findByRole("button", { name: /Archive and history/ }));
    await waitFor(() => { expect(names()).toContain("archive.auto"); });
  });

  it("finds a setting that does not count now, and says which choice makes it count instead of offering it", async () => {
    serveChanges(() => settingsAnswer([checks(ON), cadence("", ON)]));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} search="cadence" />);
    const row = (await screen.findAllByTestId("rule-setting")).find((each) => each.dataset.name === "shift.verificationEvery");
    if (row === undefined) throw new Error("the setting was not found");
    expect(row).toHaveTextContent("Counts while “When the checks run” is “Your own cadence”.");
    expect(within(row).queryByRole("textbox")).toBeNull();
  });

  it("keeps a refused value as it was typed, with the reason beside it", async () => {
    const sent = serveChanges(() => settingsAnswer([ruleSetting("forbiddenCommands", { kind: "text", value: "", builtIn: "" })]), undefined, "the pattern has no end");
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    const field = await screen.findByRole("textbox", { name: "Commands it may not run" });
    fireEvent.change(field, { target: { value: "git (push" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(await screen.findByRole("alert")).toHaveTextContent("the pattern has no end");
    expect(field).toHaveValue("git (push");
    // Leaving the field afterwards does not send the same words again.
    fireEvent.blur(field);
    expect(sent).toEqual([{ name: "forbiddenCommands", value: "git (push" }]);
  });

  it("shows what was in force on a shift that has ended, with nothing to change", async () => {
    serveChanges(() => settingsAnswer([{ ...checks("custom"), changeable: false }, { ...cadence("45 minutes", "custom"), changeable: false }], { ended: true }));
    renderWithProviders(<RuleSettings projectId="p1" place={{ kind: "shift", shiftId: "night" }} />);
    const shown = within(await screen.findByTestId("rule-settings"));
    expect(shown.getByText("45 minutes")).toBeInTheDocument();
    expect(shown.queryByRole("combobox")).toBeNull();
    expect(shown.queryByRole("button", { name: "Use the project's" })).toBeNull();
  });
});

describe("whether the agents may ask while a shift runs", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  const TOLD = "Take the sensible default and go on.";
  const TOOLS = ["toolDeny.AskUserQuestion", "toolDeny.request_user_input", "toolDeny.AskQuestion"];
  const answer = (name: string, value = TOLD): RuleSetting => ruleSetting(name, { kind: "text", value, builtIn: TOLD, source: value === TOLD ? "built-in" : "project" });
  const LABEL = "Questions while a shift runs";
  const pick = async (label: string, choice: string) => {
    fireEvent.click(screen.getByRole("combobox", { name: label }));
    fireEvent.click(await screen.findByRole("option", { name: choice }));
  };

  it("is one choice while it is the same for all, sent for each of them", async () => {
    const sent = serveChanges(() => settingsAnswer(TOOLS.map((name) => answer(name))));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    await screen.findByRole("combobox", { name: LABEL });
    expect(names()).toEqual(["toolDeny"]);
    await pick(LABEL, "It may ask you");
    await waitFor(() => { expect(sent).toEqual(TOOLS.map((name) => ({ name, value: "" }))); });
  });

  it("names the agents that share an answer once, and gives the one that may ask its shipped answer back", async () => {
    const [claude = "", ...others] = TOOLS;
    const sent = serveChanges(() => settingsAnswer([answer(claude, ""), ...others.map((name) => answer(name))]));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    expect(await screen.findByRole("combobox", { name: "Codex, Cursor" })).toHaveValue("It may not ask");
    await pick("Claude Code", "It may not ask");
    await waitFor(() => { expect(sent).toEqual([{ name: claude, reset: true }]); });
  });

  it("changes what every agent that shares a text is told at once", async () => {
    const sent = serveChanges(() => settingsAnswer(TOOLS.map((name) => answer(name))));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    fireEvent.click(await screen.findByRole("button", { name: "What the agent is told" }));
    const field = await screen.findByRole("textbox", { name: /^What the agent is told/ });
    fireEvent.change(field, { target: { value: "Write it down." } });
    fireEvent.blur(field);
    await waitFor(() => { expect(sent).toEqual(TOOLS.map((name) => ({ name, value: "Write it down." }))); });
  });
});

const CLAUDE_TOOLS = "agents.toolSelection.claude.tools";
const CODEX_FAMILIES = "agents.toolSelection.codex.tools";
const TOOL_SELECTION: readonly RuleSetting[] = [
  ruleSetting("agents.toolSelection.claude.enabled", { value: false, builtIn: false }),
  ruleSetting(CLAUDE_TOOLS, { kind: "words", value: ["Bash", "Read", "Skill"], builtIn: [], source: "project" }),
  ruleSetting("agents.toolSelection.codex.enabled", { value: false, builtIn: false }),
  ruleSetting(CODEX_FAMILIES, { kind: "picks", choices: ["web_search", "goals"], value: [], builtIn: [] }),
];

describe("a worker's tools in the settings", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  /** The project's settings with their Agents group open, for an answer that names `hosts` as unable to choose tools; the changes sent are given back. */
  const agentsGroupFor = async (hosts: readonly string[]) => {
    const sent = serveChanges(() => settingsAnswer(TOOL_SELECTION, { first: [], hostsWithoutToolSelection: hosts }));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    fireEvent.click(await screen.findByRole("button", { name: /Agents and schedules/ }));
    await waitFor(() => { expect(names()).toEqual(TOOL_SELECTION.map(({ name }) => name)); });
    return sent;
  };

  it("names each tool setting in the reader's words, and offers a list while its switch is off", async () => {
    const sent = await agentsGroupFor([]);
    for (const name of ["Claude Code: choose an agent's tools", "Claude Code: the tools an agent starts with", "Codex: choose an agent's tools", "Codex: the tool families an agent keeps"]) {
      expect(screen.getByText(name)).toBeInTheDocument();
    }
    const tools = within(screen.getByRole("group", { name: "Claude Code: the tools an agent starts with" }));
    fireEvent.change(tools.getByRole("textbox", { name: /^New entry/ }), { target: { value: "PowerShell" } });
    fireEvent.click(tools.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(sent).toEqual([{ name: CLAUDE_TOOLS, value: ["Bash", "Read", "Skill", "PowerShell"] }]); });
  });

  it("offers Codex's tool families by the names Codex gives them", async () => {
    const sent = await agentsGroupFor([]);
    const families = within(screen.getByRole("group", { name: "Codex: the tool families an agent keeps" }));
    fireEvent.click(families.getByRole("combobox"));
    fireEvent.click(await screen.findByRole("option", { name: "web_search" }));
    await waitFor(() => { expect(sent).toEqual([{ name: CODEX_FAMILIES, value: ["web_search"] }]); });
  });

  it("says which agents' workers keep every tool", async () => {
    await agentsGroupFor(["Antigravity", "Cursor"]);
    expect(screen.getByTestId("keeps-every-tool")).toHaveTextContent("On Antigravity or Cursor, an agent the shift starts keeps every tool: its tools cannot be chosen.");
  });

  it("says it in a search only beside a tool setting it finds", async () => {
    serveChanges(() => settingsAnswer([...TOOL_SELECTION, ruleSetting("agents.coordinator.waitMinutes")], { first: [], hostsWithoutToolSelection: ["Cursor"] }));
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    const search = await openSearch("Find a setting");
    fireEvent.change(search, { target: { value: "waitMinutes" } });
    await waitFor(() => { expect(names()).toEqual(["agents.coordinator.waitMinutes"]); });
    expect(screen.queryByTestId("keeps-every-tool")).not.toBeInTheDocument();
    fireEvent.change(search, { target: { value: "toolSelection" } });
    await waitFor(() => { expect(names()).toEqual(TOOL_SELECTION.map(({ name }) => name)); });
    expect(screen.getByTestId("keeps-every-tool")).toBeInTheDocument();
  });

  it("says nothing of the kind when every agent can choose its tools", async () => {
    await agentsGroupFor([]);
    expect(screen.queryByTestId("keeps-every-tool")).not.toBeInTheDocument();
  });
});

describe("a setting whose hint names the records folder", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("names the folder the project keeps its records in", async () => {
    serve(["archive.root"]);
    renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} />);
    expect(await screen.findByText("Inside notes/night.")).toBeInTheDocument();
  });
});

const BUILT_IN: HistoryRules = { source: HISTORY_RULES_SOURCES.builtIn, file: "/plugin/keep-drop.md", text: "# What is kept\n\n## Keep\n\n- every decision;\n", copy: null, extra: null };
const COPY: HistoryRulesCopy = { setting: HISTORY_RULES_SETTING, named: "docs/history.md", standing: TEMPLATE_STANDINGS.current, madeFrom: "0.62.1", builtIn: "keep-drop.md", difference: [], goesWithReset: false };
const EXTRA: ExtraHistoryRules = { named: ".nightshift/settings/extra-history-rules.md", text: "- every price;\n" };

/** The rules once a change to them is made. */
const changed = (rules: HistoryRules, { action, text = "" }: HistoryRulesChange): HistoryRules => {
  switch (action) {
    case HISTORY_RULES_ACTIONS.save:
      return { ...rules, source: HISTORY_RULES_SOURCES.copy, text, copy: COPY };
    case HISTORY_RULES_ACTIONS.saveExtra:
      return { ...rules, extra: { ...EXTRA, text: `${text}\n` } };
    case HISTORY_RULES_ACTIONS.removeExtra:
      return { ...rules, extra: null };
    default:
      return BUILT_IN;
  }
};

/** The history rules as the project's settings show them, and the changes sent to them. */
const openRules = async (rules: HistoryRules, search: string = HISTORY_RULES_SETTING) => {
  const sent: unknown[] = [];
  let now = rules;
  stubFetch(({ url, method, body }) => {
    if (url === API_PATHS.projects) return Response.json(PROJECTS);
    if (!url.endsWith("/history-rules")) return Response.json(settingsAnswer([ruleSetting(HISTORY_RULES_SETTING, { kind: "text", value: "", builtIn: "" })]));
    if (method === "POST") {
      sent.push(body);
      now = changed(now, body as HistoryRulesChange);
    }
    return Response.json({ rules: now });
  });
  // A search opens the group the setting is in.
  renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} search={search} />);
  return { panel: within(await screen.findByTestId("history-rules")), sent, elsewhere: (text: string) => { now = { ...now, text }; } };
};

describe("the history rules in a project's settings", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it.each(["clean-up", "cleanup", "rules"])("are found by the word %s", async (word) => {
    const { panel } = await openRules(BUILT_IN, word);
    expect(panel.getByText("every decision;")).toBeInTheDocument();
  });

  it("shows the built-in rules in full, and saves the whole text a person edited as theirs", async () => {
    const { panel, sent } = await openRules(BUILT_IN);
    expect(panel.getByText("every decision;")).toBeInTheDocument();
    expect(panel.queryByRole("button", { name: "Reset to built-in" })).toBeNull();
    fireEvent.click(panel.getByRole("button", { name: "Edit" }));
    fireEvent.change(await panel.findByRole("textbox", { name: "Text of Keep" }), { target: { value: "\n- every price;\n" } });
    fireEvent.click(panel.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ action: HISTORY_RULES_ACTIONS.save, text: "# What is kept\n\n## Keep\n\n- every price;\n" }]); });
    expect(await screen.findByText("every price;")).toBeInTheDocument();
    expect(screen.getByTestId("history-rules")).toHaveAttribute("data-source", HISTORY_RULES_SOURCES.copy);
  });

  it("saves a rule typed in the extra box without a copy of the rules in use, and takes it away when the box is saved empty", async () => {
    const { sent } = await openRules(BUILT_IN);
    const box = within(screen.getByTestId("extra-history-rules"));
    const field = box.getByRole("textbox", { name: "Your extra rules" });
    const save = box.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    fireEvent.change(field, { target: { value: "- every price;" } });
    fireEvent.click(save);
    expect(await box.findByText(EXTRA.named)).toBeInTheDocument();
    expect(sent).toEqual([{ action: HISTORY_RULES_ACTIONS.saveExtra, text: "- every price;" }]);
    expect(screen.getByTestId("history-rules")).toHaveAttribute("data-source", HISTORY_RULES_SOURCES.builtIn);
    fireEvent.change(field, { target: { value: "" } });
    await waitFor(() => { expect(save).toBeEnabled(); });
    fireEvent.click(save);
    await waitFor(() => { expect(sent.at(-1)).toEqual({ action: HISTORY_RULES_ACTIONS.removeExtra }); });
    await waitFor(() => { expect(box.queryByText(EXTRA.named)).toBeNull(); });
  });

  it("goes back to the built-in rules only after a yes, which says the person's own file stays", async () => {
    const { panel, sent } = await openRules({ ...BUILT_IN, source: HISTORY_RULES_SOURCES.copy, copy: COPY });
    fireEvent.click(panel.getByRole("button", { name: "Reset to built-in" }));
    const asked = await screen.findByRole("dialog");
    expect(asked).toHaveTextContent("docs/history.md");
    expect(sent).toEqual([]);
    fireEvent.click(within(asked).getByRole("button", { name: "Reset to built-in" }));
    await waitFor(() => { expect(sent).toEqual([{ action: HISTORY_RULES_ACTIONS.reset }]); });
    await waitFor(() => { expect(screen.getByTestId("history-rules")).toHaveAttribute("data-source", HISTORY_RULES_SOURCES.builtIn); });
  });

  it("shows what a copy and the changed built-in rules say differently, until the person has compared them", async () => {
    const difference = [{ side: LINE_SIDES.own, text: "- every price;" }, { side: LINE_SIDES.builtIn, text: "- every question;" }];
    const { panel, sent } = await openRules({ ...BUILT_IN, source: HISTORY_RULES_SOURCES.copy, copy: { ...COPY, standing: TEMPLATE_STANDINGS.changed, difference } });
    const notice = panel.getByTestId("history-rules-standing");
    expect(within(notice).getByText("- every price;").parentElement).toHaveAttribute("data-side", LINE_SIDES.own);
    expect(within(notice).getByText("- every question;").parentElement).toHaveAttribute("data-side", LINE_SIDES.builtIn);
    fireEvent.click(within(notice).getByRole("button", { name: "I have compared them" }));
    await waitFor(() => { expect(sent).toEqual([{ action: HISTORY_RULES_ACTIONS.seen }]); });
  });

  it("keep the form open with what is typed while the person compares, and say when the rules changed in another window", async () => {
    const difference = [{ side: LINE_SIDES.own, text: "- every price;" }];
    const { panel, sent, elsewhere } = await openRules({ ...BUILT_IN, source: HISTORY_RULES_SOURCES.copy, copy: { ...COPY, standing: TEMPLATE_STANDINGS.changed, difference } });
    fireEvent.click(panel.getByRole("button", { name: "Edit" }));
    const field = await panel.findByRole("textbox", { name: "Text of Keep" });
    fireEvent.change(field, { target: { value: "\n- mine;\n" } });
    elsewhere("# What is kept\n\n## Keep\n\n- theirs;\n");
    fireEvent.click(panel.getByRole("button", { name: "I have compared them" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    elsewhere("# What is kept\n\n## Keep\n\n- theirs;\n");
    const extra = within(screen.getByTestId("extra-history-rules"));
    fireEvent.change(extra.getByRole("textbox", { name: "Your extra rules" }), { target: { value: "- every price;" } });
    fireEvent.click(extra.getByRole("button", { name: "Save" }));
    expect(await panel.findByTestId("changed-since")).toHaveTextContent("- theirs;");
    expect(field).toHaveValue("\n- mine;\n");
    expect(panel.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.click(panel.getByRole("button", { name: "Take what it says now" }));
    expect(panel.getByRole("textbox", { name: "Text of Keep" })).toHaveValue("\n- theirs;\n");
  });
});
