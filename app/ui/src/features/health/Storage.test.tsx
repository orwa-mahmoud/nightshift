import type { BuildCleared, LeftWorktree, ProjectStorage, StorageGives, StorageTree } from "@contracts/health";
import { screen, within } from "@testing-library/react";
import { NOTHING_FREED } from "@shared/freed";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { settingsAnswer } from "../../../test/rule-settings";
import { ShiftFolders, StorageOverview } from "./Storage";

const GB = 1_000_000_000;
const CLEAR = "Clear the build output of Fix the lamp";
const TREE: StorageTree = { path: "/w/.nightshift/worktrees/a1", bytes: 3 * GB, build: 2 * GB, clearing: false, shift: "Fix the lamp", shiftId: "night", standing: "finished" };
const gives = (paths: readonly string[], build: boolean, bytes: number, least = bytes): StorageGives => ({ pieces: paths.map((path) => ({ path, build })), freed: { least, most: bytes } });
const LARGE: ProjectStorage = { state: "measured", bytes: 4 * GB, at: 1_700_000_000_000, due: false, colour: "alert", warnAt: 500, alertAt: 2000, parts: { worktrees: GB, build: 2 * GB, logs: GB / 2, records: GB / 2 }, trees: [TREE], gives: [gives([TREE.path], true, 2 * GB), gives([TREE.path], false, GB)] };

const open = (read: () => ProjectStorage, answer?: () => BuildCleared, archiving = { can: () => true, ask: vi.fn(), lineOf: () => null }, worktrees: readonly LeftWorktree[] = []) => {
  const sent: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url.endsWith("/worktrees-left")) return Response.json({ worktrees, gives: [] });
    if (url.endsWith("/settings")) return Response.json(settingsAnswer([]));
    if (url === "/api/projects") return Response.json({ projects: [] });
    if (method === "POST" && answer !== undefined) {
      sent.push(body);
      return Response.json(answer());
    }
    return Response.json(read());
  });
  renderWithProviders(<MemoryRouter><StorageOverview projectId="p1" freeable={NOTHING_FREED} /><ShiftFolders projectId="p1" archiving={archiving} /></MemoryRouter>);
  return { sent, archiving };
};

describe("a project's storage", () => {
  it("clears build output only after a yes, then says what it freed and what stayed", async () => {
    let cleared = false;
    const after: ProjectStorage = { ...LARGE, bytes: 2 * GB, parts: { worktrees: GB, build: 0, logs: GB / 2, records: GB / 2 }, trees: [{ ...TREE, bytes: GB, build: 0 }], gives: [] };
    const { sent } = open(() => (cleared ? after : LARGE), () => {
      cleared = true;
      return { stays: null, freed: { least: 2 * GB, most: 2 * GB }, removed: 9, kept: ["target/evidence/login.png"], failed: [] };
    });
    const row = within(await screen.findByTestId("storage-shift"));
    await userEvent.click(row.getByRole("button", { name: CLEAR }));
    const dialog = within(await screen.findByRole("dialog", { name: /2 GB/u }));
    expect(dialog.getByText(TREE.path)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Clear build output" }));
    const done = await screen.findByTestId("build-cleared");
    expect(done).toHaveTextContent("freed 2 GB");
    expect(done).toHaveTextContent("target/evidence/login.png");
    expect(sent).toEqual([{ path: TREE.path }]);
    await vi.waitFor(() => { expect(screen.getByTestId("storage-total")).toHaveTextContent("2 GB"); });
    expect(screen.queryByRole("button", { name: CLEAR })).toBeNull();
  });

  it("keeps what each shift's clear did on its own card, and calls no size freed where nothing was left", async () => {
    const other: StorageTree = { ...TREE, path: "/w/.nightshift/worktrees/b1", shift: "Sweep the hall", shiftId: "dusk" };
    let answers = [{ removed: 9, freed: 2 * GB }, { removed: 0, freed: 0 }];
    open(() => ({ ...LARGE, trees: [TREE, other] }), () => {
      const [{ removed, freed } = { removed: 0, freed: 0 }, ...rest] = answers;
      answers = rest;
      return { stays: null, freed: { least: freed, most: freed }, removed, kept: [], failed: [] };
    });
    const cardOf = (title: string) => within(screen.getAllByTestId("storage-shift").find((card) => card.textContent.includes(title)) ?? document.body);
    await screen.findAllByTestId("storage-shift");
    for (const title of [TREE.shift, other.shift]) {
      await userEvent.click(cardOf(title).getByRole("button", { name: `Clear the build output of ${title}` }));
      await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Clear build output" }));
      await cardOf(title).findByTestId("build-cleared");
    }
    expect(cardOf(TREE.shift).getByTestId("build-cleared")).toHaveTextContent("freed 2 GB");
    expect(cardOf(other.shift).getByTestId("build-cleared")).toHaveTextContent("There was no build output left to clear.");
  });

  it("offers no second clear while one goes on, also to a page that was loaded again", async () => {
    open(() => ({ ...LARGE, trees: [{ ...TREE, clearing: true }] }));
    expect(await screen.findByRole("button", { name: CLEAR })).toBeDisabled();
  });

  it("offers nothing on a worktree whose shift is at work", async () => {
    open(() => ({ ...LARGE, trees: [{ ...TREE, standing: "atWork" }] }));
    const row = within(await screen.findByTestId("storage-shift"));
    expect(row.queryAllByRole("button")).toEqual([]);
  });

  it("names what would be lost with a worktree an archived shift left before it is removed", async () => {
    const left: LeftWorktree = { path: TREE.path, branch: "night/item-3", shift: TREE.shift, shiftId: "night", archived: true, bytes: TREE.bytes, stays: "onlyThere", files: [".env"], loss: { files: [".env"], approval: "ab12" } };
    open(() => ({ ...LARGE, trees: [{ ...TREE, build: 0, standing: "archived" }] }), undefined, undefined, [left]);
    await userEvent.click(await screen.findByRole("button", { name: `Remove ${TREE.path}` }));
    expect(within(await screen.findByRole("dialog")).getByTestId("worktree-loss")).toHaveTextContent(".env");
  });

  it("says why nothing was cleared", async () => {
    open(() => LARGE, () => ({ stays: "inUse", freed: { least: 0, most: 0 }, removed: 0, kept: [], failed: [] }));
    await userEvent.click(await screen.findByRole("button", { name: CLEAR }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Clear build output" }));
    expect(await screen.findByTestId("build-cleared")).toHaveTextContent("Nothing was cleared. Someone works in it.");
  });

  it("shows the last figure while a new one is measured, and archives a finished shift", async () => {
    const { archiving } = open(() => ({ ...LARGE, due: true }));
    expect(await screen.findByTestId("storage-total")).toHaveTextContent("4 GB");
    await userEvent.click(screen.getByRole("button", { name: "Archive Fix the lamp" }));
    expect(archiving.ask).toHaveBeenCalledWith("night");
  });

  it("says how much archiving a shift frees, and leaves out a folder that stays", async () => {
    const merged: LeftWorktree = { path: "/w/.nightshift/worktrees/a2", branch: "night/item-4", shift: TREE.shift, shiftId: "night", archived: false, bytes: GB, stays: null, files: [], loss: null };
    const kept: LeftWorktree = { ...merged, path: TREE.path, branch: "night/item-3", stays: "notMerged" };
    open(() => ({ ...LARGE, trees: [{ ...TREE, build: 0 }, { ...TREE, path: merged.path, bytes: GB, build: 0 }], gives: [gives([merged.path], false, GB), gives([TREE.path], false, 3 * GB)] }), undefined, undefined, [merged, kept]);
    const card = within(await screen.findByTestId("storage-shift"));
    expect(await card.findByText("Frees 1 GB")).toBeInTheDocument();
    expect(card.getByText(/Its work is not merged/u)).toBeInTheDocument();
  });

  it("claims only the room that comes back when another copy keeps the rest", async () => {
    const other: StorageTree = { ...TREE, path: "/w/.nightshift/worktrees/b1", shift: "Sweep the hall", shiftId: "dusk", standing: "open" };
    const shared = gives([TREE.path, other.path], true, GB, 0);
    open(() => ({ ...LARGE, trees: [TREE, other], gives: [gives([TREE.path], true, GB / 2), gives([other.path], true, GB / 4), shared] }));
    const cards = await screen.findAllByTestId("storage-shift");
    expect(cards.map((card) => within(card).getByText(/^Frees \d/u).textContent)).toEqual(["Frees 500 MB", "Frees 250 MB"]);
    await userEvent.click(screen.getByRole("button", { name: CLEAR }));
    expect(within(await screen.findByRole("dialog")).getByText(/500 MB\. Other copies on this disk use the rest/u)).toBeInTheDocument();
  });

  it("counts what the worktrees of one shift share once, and says up to where the disk cannot tell", async () => {
    const second: StorageTree = { ...TREE, path: "/w/.nightshift/worktrees/a2" };
    open(() => ({ ...LARGE, trees: [TREE, second], gives: [gives([TREE.path], true, GB / 2), gives([TREE.path, second.path], true, GB, 0)] }));
    expect(await screen.findByText("Frees up to 1.5 GB")).toBeInTheDocument();
  });
});
