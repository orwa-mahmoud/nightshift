import type { LeftWorktree } from "@contracts/health";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ActionCatalog } from "../catalog/catalog";
import { StayedWorktrees } from "./StayedWorktrees";
import { REMOVE_WORKTREE_KEY } from "./use-remove-worktree";

const MB = 1_000_000;
const KEPT: LeftWorktree = { path: "/w/.nightshift/worktrees/a1", branch: "night/item-3", shift: "Night", shiftId: "night", archived: true, bytes: 3 * MB, stays: "onlyThere", files: [".env"], loss: { files: [".env", "notes.md"], approval: "ab12" } };
const LOCKED: LeftWorktree = { ...KEPT, path: "/w/.nightshift/worktrees/b2", stays: "locked", files: [], loss: null };
const OTHER: LeftWorktree = { ...KEPT, path: "/w/.nightshift/worktrees/c3", shift: "Day", shiftId: "day" };

const open = (left: LeftWorktree[]) => {
  const sent: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (!url.endsWith("/worktrees-left")) return Response.json({ projects: [] });
    if (method !== "POST") return Response.json({ gives: [], worktrees: left });
    sent.push(body);
    return Response.json({ removed: true, said: "ok", worktrees: [], gives: [] });
  });
  const catalog = new ActionCatalog();
  renderWithProviders(<MemoryRouter><StayedWorktrees projectId="p1" shiftIds={["night"]} /></MemoryRouter>, { catalog });
  return { sent, catalog };
};

describe("the worktrees an archived shift left", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names every file that would be lost before one goes, and sends the approval of exactly those", async () => {
    const { sent } = open([KEPT, LOCKED, OTHER]);
    const [kept, locked, ...others] = await screen.findAllByTestId("left-worktree");
    expect(others).toEqual([]);
    expect(kept).toHaveTextContent("3 MB");
    expect(within(locked ?? document.body).queryByRole("button", { name: "Remove" })).toBeNull();
    await userEvent.click(within(kept ?? document.body).getByRole("button", { name: "Remove" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByTestId("worktree-loss")).toHaveTextContent(".envnotes.md");
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Remove" }));
    expect(await screen.findByTestId("worktree-removed")).toHaveTextContent("night/item-3");
    expect(sent).toEqual([{ path: KEPT.path, approval: "ab12" }]);
  });

  it("removes nothing for an agent that does not name every file that would be lost", async () => {
    const { sent, catalog } = open([KEPT]);
    await screen.findByTestId("left-worktree");
    const result = await catalog.execute({ key: REMOVE_WORKTREE_KEY, args: { projectId: "p1", path: KEPT.path, losing: [".env"] }, idempotencyKey: "one", byPerson: true });
    await waitFor(() => { expect(JSON.stringify(result)).toContain("notes.md"); });
    expect(sent).toEqual([]);
  });
});
