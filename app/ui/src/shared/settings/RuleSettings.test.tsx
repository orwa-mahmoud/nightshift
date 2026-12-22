import { API_PATHS } from "@contracts/api";
import type { RuleSetting } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { type ExtraHistoryRules, HISTORY_RULES_ACTIONS, HISTORY_RULES_SOURCES, type HistoryRules, type HistoryRulesChange, type HistoryRulesCopy, LINE_SIDES, TEMPLATE_STANDINGS } from "@contracts/templates";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { fill } from "../../../test/fill";
import { renderWithProviders } from "../../../test/render";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { RuleSettings } from "./RuleSettings";
import { PROJECT_SETTINGS } from "./rules";

const setting = (name: string): RuleSetting => ({ name, kind: "switch", choices: [], minimum: null, nullable: false, description: "", value: true, source: "built-in", project: null, builtIn: true, differs: false, changeable: true });
const PROJECTS: ProjectsResponse = { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", records: "notes/night", state: "ready" }] };
/** Serves the project list, and the settings of these names for any other read. */
const serve = (settings: readonly string[]) => stubFetch(({ url }) => Response.json(url === API_PATHS.projects ? PROJECTS : { settings: settings.map((name) => setting(name)) }));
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
    const field = await screen.findByRole<HTMLInputElement>("textbox", { name: "Find a setting" });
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
const openRules = async (rules: HistoryRules) => {
  const sent: unknown[] = [];
  let now = rules;
  stubFetch(({ url, method, body }) => {
    if (url === API_PATHS.projects) return Response.json(PROJECTS);
    if (!url.endsWith("/history-rules")) return Response.json({ settings: [{ ...setting(HISTORY_RULES_SETTING), kind: "text", value: "", builtIn: "" }] });
    if (method === "POST") {
      sent.push(body);
      now = changed(now, body as HistoryRulesChange);
    }
    return Response.json({ rules: now });
  });
  // A search opens the group the setting is in.
  renderWithProviders(<RuleSettings projectId="p1" place={PROJECT_SETTINGS} search={HISTORY_RULES_SETTING} />);
  return { panel: within(await screen.findByTestId("history-rules")), sent };
};

describe("the history rules in a project's settings", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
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
});
