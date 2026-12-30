import type { CleanHistoryEntry, CleanPass, LeftWorktree } from "@contracts/health";
import { inOwnOrder, leftToRight } from "@core/direction";
import { formatSpan } from "@core/span";
import type { ProjectsResponse } from "@contracts/projects";
import type { ShiftsResponse } from "@contracts/shifts";
import { AGENT_ROLES } from "@contracts/shifts";
import { ActionCatalog } from "@shared/catalog/catalog";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { pathInProject } from "@shared/projects/path-in-project";
import { LeftWorktrees } from "./LeftWorktrees";
import { Maintenance } from "./Maintenance";

const ROOT = "/work/harbor";
const KB = 1000;

const PREVIEW: CleanPass = {
  candidates: [
    { path: `${ROOT}/.nightshift/shifts/night/run/.shift-pulse`, key: "shiftPulse", bytes: 2 * KB, freed: { least: 2 * KB, most: 2 * KB }, reason: "its run finished", depends: ["runDir"] },
    { path: "/tmp/ns-provision-7/scratch", key: "provisionScratch", bytes: KB, freed: { least: KB, most: KB }, reason: "no provisioning transaction is open", why: "noInstall", depends: [] },
  ],
  skipped: [{ path: `${ROOT}/.nightshift/shifts/day/run/.lease`, key: "lease", reason: "your settings keep disposable files for 14 days", why: "young", keepDays: 14 }],
  worktrees: [{ path: `${ROOT}/.nightshift/worktrees/ab12`, branch: "night/item-3", changes: 4 }],
  protected: { files: 12, kinds: 5 },
};

const APPLIED: CleanPass = {
  ...PREVIEW,
  removed: [{ path: `${ROOT}/.nightshift/shifts/night/run/.shift-pulse`, freed: { least: 2 * KB, most: 2 * KB } }],
  failed: [{ path: "/tmp/ns-provision-7/scratch", error: "Permission denied (os error 13)" }],
  changedSinceFound: 1,
};

const WORKTREES: LeftWorktree[] = [
  { path: `${ROOT}/.nightshift/worktrees/ab12`, branch: "night/item-3", shift: "Night", shiftId: "night", archived: false, bytes: 2 * KB, stays: null, files: [], loss: null },
  { path: `${ROOT}/.nightshift/worktrees/cd34`, branch: "night/item-4", shift: "Night", shiftId: "night", archived: false, bytes: null, stays: "changes", files: ["src/a.ts"], loss: null },
];

const HISTORY: CleanHistoryEntry[] = [
  { shift: "night", at: "2026-12-13 04:10", text: "cleaner: removed 1 leftover(s), reclaimed 2000 bytes, skipped 1, failed 2", did: { removed: true, files: 1, freed: { least: 2 * KB, most: 2 * KB }, changed: 1, failed: 2 } },
  { shift: "day", at: "2026-12-12 22:00", text: "cleaner: would remove 3 leftover(s), 9000 bytes; nothing was changed", did: { removed: false, files: 3, freed: { least: 9 * KB, most: 9 * KB }, changed: 0, failed: 0 } },
  // A shift that is not on the list any more, and a line an older core sends without its numbers.
  { shift: "filed-since", at: "2026-12-11 21:00", text: "cleaner: removed 3 leftovers (9.1 KB)" },
];

const PROJECTS: ProjectsResponse = { listPath: "/home/projects.md", projects: [{ id: "p1", name: "harbor", path: ROOT, records: ".nightshift", state: "ready" }] };
const SHIFTS: ShiftsResponse = { projectId: "p1", shifts: [emptyShift("night"), emptyShift("day"), emptyShift("night-helper", { role: AGENT_ROLES.builder })] };

let posts: { url: string; body: unknown }[];
let previews: string[];

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <Maintenance projectId="p1" />
      <LeftWorktrees projectId="p1" />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("Maintenance", () => {
  beforeEach(() => {
    posts = [];
    previews = [];
    stubFetch(({ url, method, body }) => {
      if (url.startsWith("/api/projects/p1/maintenance/clean")) {
        if (method === "POST") {
          posts.push({ url, body });
          return Response.json(APPLIED);
        }
        previews.push(url);
        return Response.json(PREVIEW);
      }
      if (url === "/api/projects/p1/worktrees-left") {
        if (method !== "POST") return Response.json({ gives: [], worktrees: WORKTREES });
        posts.push({ url, body });
        return Response.json({ removed: true, said: "ok", worktrees: WORKTREES.slice(1) });
      }
      if (url === "/api/projects/p1/maintenance/history") return Response.json({ entries: HISTORY });
      if (url === "/api/projects/p1/shifts") return Response.json(SHIFTS);
      if (url === "/api/projects") return Response.json(PROJECTS);
      return new Response(null, { status: 404 });
    });
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("names a path inside the project from the project, and one outside it as written", () => {
    expect(pathInProject(ROOT, `${ROOT}/.nightshift/locks/a`)).toBe(".nightshift/locks/a");
    expect(pathInProject(`${ROOT}/`, `${ROOT}/x`)).toBe("x");
    expect(pathInProject(ROOT, "/work/harbor-two/x")).toBe("/work/harbor-two/x");
    expect(pathInProject("C:\\work\\harbor", "C:\\work\\harbor\\.nightshift\\x")).toBe(".nightshift\\x");
  });

  it("previews every shift: each candidate, what it skips and why, and the protected count", async () => {
    start();
    const candidates = await screen.findAllByTestId("clean-candidate");
    expect(previews).toEqual(["/api/projects/p1/maintenance/clean"]);
    expect(screen.getByTestId("clean-summary")).toHaveTextContent("2 leftovers can be removed, which frees 3 kB.");
    const pulse = within(candidates[0] ?? document.body);
    expect(pulse.getByText(".nightshift/shifts/night/run/.shift-pulse")).toBeInTheDocument();
    expect(pulse.getByText("shiftPulse")).toBeInTheDocument();
    expect(pulse.getByText("2 kB")).toBeInTheDocument();
    expect(pulse.getByText("its run finished")).toBeInTheDocument();
    expect(pulse.getByText("Made from: runDir")).toBeInTheDocument();
    // Outside the project, the path is shown whole.
    const scratch = within(candidates[1] ?? document.body);
    expect(scratch.getByText("/tmp/ns-provision-7/scratch")).toBeInTheDocument();
    expect(scratch.getByText("No installation is under way.")).toBeInTheDocument();
    // What it leaves is one press away.
    await userEvent.click(screen.getByRole("button", { name: /it leaves, and why/u }));
    const skip = within(screen.getByTestId("clean-skip"));
    expect(skip.getByText(".nightshift/shifts/day/run/.lease")).toBeInTheDocument();
    expect(skip.getByText("Your settings keep temporary files for 14 days.")).toBeInTheDocument();
    expect(screen.getByTestId("clean-protected")).toHaveTextContent("12 records of 5 kinds are protected");
  });

  it("removes a worktree whose work is merged once asked, and says why another one stays", async () => {
    start();
    await userEvent.click(await within(await screen.findByTestId("left-worktrees")).findByRole("button", { expanded: false }));
    const [merged, changed] = await screen.findAllByTestId("left-worktree");
    const other = within(changed ?? document.body);
    expect(other.getByText("It holds changes that are not committed.")).toBeInTheDocument();
    expect(other.getByText("src/a.ts")).toBeInTheDocument();
    expect(other.queryByRole("button", { name: "Remove" })).toBeNull();
    await userEvent.click(await within(merged ?? document.body).findByRole("button", { name: "Remove" }));
    expect(posts).toEqual([]);
    const asked = within(await screen.findByRole("dialog"));
    expect(asked.getByText(".nightshift/worktrees/ab12")).toBeInTheDocument();
    expect(asked.getByText("night/item-3")).toBeInTheDocument();
    await userEvent.click(asked.getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/worktrees-left", body: { path: `${ROOT}/.nightshift/worktrees/ab12` } }]); });
    await waitFor(() => { expect(screen.getAllByTestId("left-worktree")).toHaveLength(1); });
    expect(screen.getByTestId("worktree-removed")).toHaveTextContent("night/item-3");
  });

  it("previews one shift picked from the project's shifts", async () => {
    start();
    await screen.findAllByTestId("clean-candidate");
    await userEvent.click(screen.getByRole("combobox", { name: "Shifts" }));
    // A helper works one item of a shift, so only the shifts are offered.
    expect(screen.queryByRole("option", { name: "night-helper" })).toBeNull();
    await userEvent.click(await screen.findByRole("option", { name: "day" }));
    await waitFor(() => { expect(previews).toContain("/api/projects/p1/maintenance/clean?shift=day"); });
    expect(posts).toEqual([]);
  });

  it("asks first, naming the count and size, then applies the chosen run and shows what was removed, what failed and what changed", async () => {
    start();
    await screen.findAllByTestId("clean-candidate");
    await userEvent.click(screen.getByRole("combobox", { name: "Shifts" }));
    await userEvent.click(await screen.findByRole("option", { name: "night" }));
    await waitFor(() => { expect(previews).toContain("/api/projects/p1/maintenance/clean?shift=night"); });
    await userEvent.click(screen.getByRole("button", { name: "Remove them" }));
    const confirm = await screen.findByRole("dialog", { name: "Remove 2 leftovers and free 3 kB?" });
    expect(posts).toEqual([]);
    await userEvent.click(within(confirm).getByRole("button", { name: "Remove them" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/maintenance/clean", body: { shift: "night" } }]); });
    const applied = await screen.findByTestId("clean-applied");
    expect(applied).toHaveTextContent("Removed 1 leftover, which freed 2 kB.");
    expect(within(screen.getByTestId("clean-removed")).getByText(".nightshift/shifts/night/run/.shift-pulse")).toBeInTheDocument();
    const failed = within(screen.getByTestId("clean-failed"));
    expect(failed.getByText("/tmp/ns-provision-7/scratch")).toBeInTheDocument();
    expect(failed.getByText("Permission denied (os error 13)")).toBeInTheDocument();
    expect(screen.getByTestId("clean-changed")).toHaveTextContent("1 was left because it changed after the preview.");
  });

  it("removes nothing when the person cancels", async () => {
    start();
    await screen.findAllByTestId("clean-candidate");
    await userEvent.click(screen.getByRole("button", { name: "Remove them" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(posts).toEqual([]);
  });

  it("lists past passes newest first, saying what each did, or as the shift log wrote one it cannot word", async () => {
    start();
    const rows = await screen.findAllByTestId("clean-history");
    expect(rows.map((row) => row.textContent)).toEqual([
      `${formatSpan("en", "2026-12-13 04:10")} · Shift ${inOwnOrder("night")} · Removed 1 leftover, which freed 2 kB. 1 was left because it changed after the preview. Could not be removed: 2.`,
      `${formatSpan("en", "2026-12-12 22:00")} · Shift ${inOwnOrder("day")} · Looked only. Could be removed: 3, which would free 9 kB.`,
      `${formatSpan("en", "2026-12-11 21:00")} · Shift ${leftToRight("filed-since")} · cleaner: removed 3 leftovers (9.1 KB)`,
    ]);
  });

  it("holds an agent's cleanup for the person's approval, and previews for it without asking", async () => {
    const catalog = start();
    await screen.findAllByTestId("clean-candidate");
    const preview = await catalog.execute({ key: "maintenance.preview", args: { projectId: "p1", shift: "" }, idempotencyKey: "agent-preview" });
    expect(preview.status).toBe("executed");
    const apply = await catalog.execute({ key: "maintenance.clean", args: { projectId: "p1", shift: "" }, idempotencyKey: "agent-clean" });
    expect(apply.status).toBe("awaiting-approval");
    expect(posts).toEqual([]);
  });
});
