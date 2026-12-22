import type { RuleSetting } from "@contracts/plans";
import { screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { fill } from "../../../test/fill";
import { renderWithProviders } from "../../../test/render";
import { RuleSettings } from "./RuleSettings";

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
