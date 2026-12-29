import { TOLD_KINDS, TOLD_OWNERS, TOLD_STANDINGS, type ToldEntry, type ToldResponse } from "@contracts/told";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ToldButton } from "./ToldButton";

const entry = (name: string, over: Partial<ToldEntry>): ToldEntry => ({ kind: TOLD_KINDS.instructions, part: null, owner: TOLD_OWNERS.person, name, description: "", path: null, text: `Words of ${name}.`, standing: TOLD_STANDINGS.whole, tokens: 100, changed: false, lock: null, ...over });

const open = async (entries: readonly ToldEntry[], over: Partial<ToldResponse> = {}) => {
  stubFetch(() => Response.json({ host: "claude", reported: true, known: true, entries, ...over } satisfies ToldResponse));
  renderWithProviders(<MemoryRouter><ToldButton of={{ projectId: "p1", shiftId: "night" }} /></MemoryRouter>);
  await userEvent.click(await screen.findByRole("button", { name: "Context" }));
  return within(await screen.findByRole("dialog"));
};

describe("what an agent was told", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("draws what the agent holds, tells the shortened apart, and keeps what it reads later out of the picture", async () => {
    const dialog = await open([
      entry("AGENTS.md", { tokens: 9000 }),
      entry("MEMORY.md", { kind: TOLD_KINDS.memory, standing: TOLD_STANDINGS.start, tokens: 3000 }),
      entry("api-rules.md", { standing: TOLD_STANDINGS.later, tokens: 800 }),
    ]);
    const blocks = await dialog.findAllByTestId("context-block");
    expect(blocks.map(({ dataset }) => [dataset.kind, dataset.hold])).toEqual([["instructions", "held"], ["memory", "short"]]);
    expect(dialog.getAllByTestId("context-later")).toHaveLength(1);
    await userEvent.click(dialog.getByRole("button", { name: /^AGENTS\.md/ }));
    expect(await screen.findByText("Words of AGENTS.md.")).toBeVisible();
  });

  it("joins the many small ones of a kind, and lists that kind by name when they are pressed", async () => {
    const skills = Array.from({ length: 40 }, (_, at) => entry(`skill-${String(at)}`, { kind: TOLD_KINDS.skill, standing: TOLD_STANDINGS.named, tokens: 50 }));
    const dialog = await open([entry("AGENTS.md", { tokens: 9000 }), ...skills]);
    expect(await dialog.findAllByTestId("context-block")).toHaveLength(2);
    await userEvent.click(dialog.getByRole("button", { name: /40/ }));
    await userEvent.type(await dialog.findByRole("searchbox"), "skill-39");
    expect(dialog.getAllByTestId("told-entry")).toHaveLength(1);
    await userEvent.clear(dialog.getByRole("searchbox"));
    await userEvent.click(dialog.getByRole("button", { name: "Show every kind" }));
    expect(dialog.getByText("AGENTS.md")).toBeVisible();
  });
});
