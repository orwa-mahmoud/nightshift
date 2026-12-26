import type { BuildCleared, LeftWorktree, ProjectStorage, StorageTree } from "@contracts/health";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { Storage } from "./Storage";

const GB = 1_000_000_000;
const TREE: StorageTree = { path: "/w/.nightshift/worktrees/a1", bytes: 3 * GB, build: 2 * GB, shift: "Fix the lamp", shiftId: "night", standing: "finished" };
const LARGE: ProjectStorage = { state: "measured", bytes: 4 * GB, at: 1_700_000_000_000, due: false, colour: "alert", warnAt: 500, alertAt: 2000, parts: { worktrees: GB, build: 2 * GB, logs: GB / 2, records: GB / 2 }, trees: [TREE] };

const open = (read: () => ProjectStorage, answer?: () => BuildCleared, archiving = { can: () => true, ask: vi.fn() }, worktrees: readonly LeftWorktree[] = []) => {
  const sent: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url.endsWith("/worktrees-left")) return Response.json({ worktrees });
    if (url === "/api/projects") return Response.json({ projects: [] });
    if (method === "POST" && answer !== undefined) {
      sent.push(body);
      return Response.json(answer());
    }
    return Response.json(read());
  });
  renderWithProviders(<MemoryRouter><Storage projectId="p1" archiving={archiving} /></MemoryRouter>);
  return { sent, archiving };
};

describe("a project's storage", () => {
  it("clears build output only after a yes, then says what it freed and what stayed", async () => {
    let cleared = false;
    const after: ProjectStorage = { ...LARGE, bytes: 2 * GB, parts: { worktrees: GB, build: 0, logs: GB / 2, records: GB / 2 }, trees: [{ ...TREE, bytes: GB, build: 0 }] };
    const { sent } = open(() => (cleared ? after : LARGE), () => {
      cleared = true;
      return { stays: null, bytes: 2 * GB, kept: ["target/evidence/login.png"], failed: [] };
    });
    const row = within(await screen.findByTestId("storage-tree"));
    await userEvent.click(row.getByRole("button", { name: "Clear it" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByText(/2 GB goes/u)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Clear it" }));
    const done = await screen.findByTestId("build-cleared");
    expect(done).toHaveTextContent("Cleared 2 GB");
    expect(done).toHaveTextContent("target/evidence/login.png");
    expect(sent).toEqual([{ path: TREE.path }]);
    await vi.waitFor(() => { expect(screen.getByTestId("storage-total")).toHaveTextContent("2 GB"); });
    expect(screen.queryByRole("button", { name: "Clear it" })).toBeNull();
  });

  it("offers nothing on a worktree whose shift is at work", async () => {
    open(() => ({ ...LARGE, trees: [{ ...TREE, standing: "atWork" }] }));
    const row = within(await screen.findByTestId("storage-tree"));
    expect(row.queryAllByRole("button")).toEqual([]);
  });

  it("names what would be lost with a worktree an archived shift left before it is removed", async () => {
    const left: LeftWorktree = { path: TREE.path, branch: "night/item-3", shift: TREE.shift, shiftId: "night", archived: true, bytes: TREE.bytes, stays: "onlyThere", files: [".env"], loss: { files: [".env"], approval: "ab12" } };
    open(() => ({ ...LARGE, trees: [{ ...TREE, build: 0, standing: "archived" }] }), undefined, undefined, [left]);
    await userEvent.click(await screen.findByRole("button", { name: "Remove" }));
    expect(within(await screen.findByRole("dialog")).getByTestId("worktree-loss")).toHaveTextContent(".env");
  });

  it("says why nothing was cleared", async () => {
    open(() => LARGE, () => ({ stays: "inUse", bytes: 0, kept: [], failed: [] }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear it" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Clear it" }));
    expect(await screen.findByTestId("build-cleared")).toHaveTextContent("Nothing was cleared. Someone works in it.");
  });

  it("shows the last figure while a new one is measured, and archives a finished shift", async () => {
    const { archiving } = open(() => ({ ...LARGE, due: true }));
    expect(await screen.findByTestId("storage-total")).toHaveTextContent("4 GB");
    await userEvent.click(screen.getByRole("button", { name: "Archive it" }));
    expect(archiving.ask).toHaveBeenCalledWith("night");
  });
});
