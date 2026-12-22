import type { RuleSetting } from "@contracts/plans";
import { HISTORY_RULES_ACTIONS, HISTORY_RULES_SOURCES, type HistoryRules, type HistoryRulesCopy, LINE_SIDES, TEMPLATE_STANDINGS } from "@contracts/templates";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { fill } from "../../../test/fill";
import { renderWithProviders } from "../../../test/render";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { RuleSettings } from "./RuleSettings";
import { PROJECT_SETTINGS } from "./rules";

const setting = (name: string): RuleSetting => ({ name, kind: "switch", choices: [], minimum: null, nullable: false, description: "", value: true, source: "built-in", project: null, builtIn: true, differs: false, changeable: true });
const names = () => screen.queryAllByTestId("rule-setting").map((row) => row.dataset.name);

describe("the search of a plan's settings", () => {
  beforeEach(() => {
    stubFetch(() => new Response(JSON.stringify({ settings: [setting("shift.commit"), setting("archive.auto")] }), { status: 200, headers: { "content-type": "application/json" } }));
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
});

const BUILT_IN: HistoryRules = { source: HISTORY_RULES_SOURCES.builtIn, file: "/plugin/keep-drop.md", text: "# What is kept\n\n## Keep\n\n- every decision;\n", copy: null };
const COPY: HistoryRulesCopy = { setting: HISTORY_RULES_SETTING, named: "docs/history.md", standing: TEMPLATE_STANDINGS.current, madeFrom: "0.62.1", builtIn: "keep-drop.md", difference: [], goesWithReset: false };

/** The history rules as the project's settings show them, and the changes sent to them. */
const openRules = async (rules: HistoryRules) => {
  const sent: unknown[] = [];
  let now = rules;
  stubFetch(({ url, method, body }) => {
    if (!url.endsWith("/history-rules")) return Response.json({ settings: [{ ...setting(HISTORY_RULES_SETTING), kind: "text", value: "", builtIn: "" }] });
    if (method === "POST") {
      sent.push(body);
      const { action, text } = body as { action: string; text?: string };
      now = action === HISTORY_RULES_ACTIONS.save ? { ...now, source: HISTORY_RULES_SOURCES.copy, text: text ?? "", copy: COPY } : BUILT_IN;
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
