import { ERROR_CODES } from "@contracts/api";
import { APPROVAL_POLICIES } from "@contracts/catalog";
import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionPreview } from "@contracts/health";
import { leftToRight } from "@core/direction";
import { formatSpan } from "@core/span";
import { ActionCatalog } from "@shared/catalog/catalog";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { pathInProject } from "./clean";
import { Retention } from "./Retention";

const ROOT = "/work/harbor";
const KB = 1000;
const BASE = "/api/projects/p1/maintenance/retention";

const OLD_SHIFT: RetentionCandidate = {
  path: `${ROOT}/.nightshift/archive/2026-09-01`,
  category: "filedShifts",
  rule: "archiveDays=90",
  dependencies: [],
  reason: "filed 103 days ago",
  bytes: 40 * KB,
  files: 9, contents: [],
  ageDays: 103,
  ageFrom: "ended",
  fingerprint: "f-shift",
  tracked: true,
  trackedIn: ["the receipts repository"],
  collaborators: "Anyone who pulled the receipts repository keeps their copy.",
  exported: false,
  exportedTo: null,
};

const OLD_LOG: RetentionCandidate = {
  path: `${ROOT}/.nightshift/scheduled.log`,
  category: "runtimeLogs",
  rule: "runtimeLogDays=14, policies[0].maxCount=3",
  dependencies: [`${ROOT}/.nightshift/history/index.md`],
  reason: "last written 30 days ago",
  bytes: 2 * KB,
  files: 1, contents: [],
  ageDays: 30,
  ageFrom: "modified",
  fingerprint: "f-log",
  tracked: false,
  trackedIn: [],
  collaborators: "No other clone has it.",
  exported: false,
  exportedTo: null,
};

const PREVIEW: RetentionPreview = {
  armed: null,
  storage: [
    { category: "filedShifts", items: 3, files: 12, bytes: 400 * KB },
    { category: "runtimeLogs", items: 1, files: 1, bytes: 2 * KB },
  ],
  settings: {
    runtimeLogDays: 14,
    archiveDays: 0,
    policies: [
      { name: "archiveDays", category: "filedShifts", scope: "*", maxAgeDays: 0 },
      { name: "policies[0]", category: "evidence", scope: "shifts/*", maxAgeDays: 30, maxCount: 0 },
    ],
    exclude: ["archive/keep*"],
    pin: ["archive/2026-08-01"],
  },
  problems: [],
  candidates: [OLD_SHIFT, OLD_LOG],
  protected: [
    { path: `${ROOT}/.nightshift/archive/2026-08-01`, category: "filedShifts", why: "signed", detail: "approval of item 37 by its signer" },
    { path: `${ROOT}/.nightshift/shifts/night`, category: "receipts", why: "active", detail: "" },
  ],
  excluded: [],
  skipped: [{ path: `${ROOT}/.nightshift/archive/not-a-shift`, reason: "it holds no filed shift" }],
  missing: [
    { from: `${ROOT}/.nightshift/history/index.md`, to: `${ROOT}/.nightshift/archive/2026-06-01`, expiredOn: "2026-11-02" },
    { from: `${ROOT}/.nightshift/history/index.md`, to: `${ROOT}/.nightshift/archive/2026-06-09/evidence.png`, expiredOn: null },
  ],
};

const APPLIED: RetentionApplied = {
  removed: [
    { path: OLD_SHIFT.path, bytes: OLD_SHIFT.bytes, missing: false },
    { path: `${ROOT}/.nightshift/archive/2026-09-02/evidence.png`, bytes: 0, missing: true },
  ],
  skipped: [{ path: OLD_LOG.path, reason: "it changed after the preview" }],
  failed: [],
};

const EXPORTED: RetentionExported = { archive: "/backups/harbor-retention.tar.gz", files: 10, verified: true, items: [OLD_SHIFT.path, OLD_LOG.path], skipped: [] };

let posts: { url: string; body: unknown }[];
let exportedYet: boolean;

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <Retention projectId="p1" where={(path) => pathInProject(ROOT, path)} />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("Retention", () => {
  beforeEach(() => {
    posts = [];
    exportedYet = false;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") posts.push({ url, body });
      if (url === `${BASE}/export` && method === "POST") {
        exportedYet = true;
        return Response.json(EXPORTED);
      }
      if (url === BASE && method === "POST") return Response.json(APPLIED);
      if (url === BASE) return Response.json(exportedYet ? { ...PREVIEW, candidates: PREVIEW.candidates.map((one) => ({ ...one, exported: true })) } : PREVIEW);
      return new Response(null, { status: 404 });
    });
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("previews storage, policies with their precedence, and every candidate without applying anything, and holds an agent's apply for approval", async () => {
    const catalog = start();
    const candidates = await screen.findAllByTestId("retention-candidate");
    fireEvent.click(screen.getByRole("button", { name: "Rules, and what is kept" }));
    expect(screen.getAllByTestId("retention-storage-row").map((row) => row.textContent)).toEqual(["Archived shifts312400 kB", "Runtime logs112 kB"]);
    expect(screen.getAllByTestId("retention-policy").map((row) => row.textContent)).toEqual([
      "Your setting for archived shiftsArchived shiftsAge: no limit · Size: no limit · Count: no limit",
      "Rule 1 in your listEvidenceshifts/*Age: 30 days · Size: no limit · Count: no limit",
    ]);
    const shift = within(candidates[0] ?? document.body);
    expect(shift.getByText("Your setting for archived shifts: kept for 90 days, and it is older.")).toBeInTheDocument();
    expect(shift.getByTestId("retention-age")).toHaveTextContent("103 days since its shift ended");
    expect(shift.getByTestId("retention-tracked")).toHaveTextContent("Tracked in Git (the receipts repository): removing it here does not remove it from Git history or from other clones.");
    expect(shift.getByTestId("retention-recoverable")).toHaveTextContent("Not exported");
    const log = within(candidates[1] ?? document.body);
    expect(log.getByTestId("retention-dependencies")).toHaveTextContent(`Linked from: ${leftToRight(".nightshift/history/index.md")}`);
    expect(log.getAllByTestId("retention-rule").map((line) => line.textContent)).toEqual([
      "Your setting for runtime logs: kept for 14 days, and it is older.",
      "Rule 1 in your list: only the newest are kept, up to 3, and it is past that.",
    ]);
    const preview = await catalog.execute({ key: "retention.preview", args: { projectId: "p1" }, idempotencyKey: "agent-preview" });
    expect(preview.status).toBe("executed");
    // What it removes is gone, so it is asked about even when only what cannot be undone is.
    catalog.setPolicy(APPROVAL_POLICIES.destructive);
    const apply = await catalog.execute({ key: "retention.apply", args: { projectId: "p1", paths: [OLD_SHIFT.path] }, idempotencyKey: "agent-apply" });
    expect(apply.status).toBe("awaiting-approval");
    expect(posts).toEqual([]);
  });

  it("applies exactly the candidates the person approved from the preview", async () => {
    start();
    await screen.findAllByTestId("retention-candidate");
    expect(screen.getByRole("button", { name: "Remove approved" })).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: `Approve ${leftToRight(".nightshift/archive/2026-09-01")}` }));
    await userEvent.click(screen.getByRole("button", { name: "Remove approved" }));
    const confirm = await screen.findByRole("dialog", { name: "Remove 1 approved item (40 kB)?" });
    expect(within(confirm).getByTestId("retention-confirm-unrecoverable")).toHaveTextContent("1 of them was not exported");
    expect(posts).toEqual([]);
    await userEvent.click(within(confirm).getByRole("button", { name: "Remove them" }));
    await waitFor(() => { expect(posts).toEqual([{ url: BASE, body: { approved: [{ path: OLD_SHIFT.path, fingerprint: "f-shift" }] } }]); });
  });

  it("shows why each protected item is kept, and after an apply each skip with its reason and expiry told from missing evidence", async () => {
    start();
    const kept = await screen.findAllByTestId("retention-protected");
    expect(within(kept[0] ?? document.body).getByText("It is needed to verify a signed action.")).toBeInTheDocument();
    expect(within(kept[0] ?? document.body).getByText("approval of item 37 by its signer")).toBeInTheDocument();
    expect(within(kept[1] ?? document.body).getByText("It belongs to an active shift.")).toBeInTheDocument();
    expect(within(screen.getByTestId("retention-unread")).getByText("it holds no filed shift")).toBeInTheDocument();
    expect(screen.getAllByTestId("retention-missing").map((row) => within(row).getByText(/Expired by|Missing/).textContent)).toEqual([`Expired by retention on ${formatSpan("en", "2026-11-02")}.`, "Missing: retention never expired it."]);
    await userEvent.click(screen.getByRole("button", { name: "Approve all" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove approved" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove them" }));
    const applied = await screen.findByTestId("retention-applied");
    expect(posts).toEqual([{ url: BASE, body: { approved: [{ path: OLD_SHIFT.path, fingerprint: "f-shift" }, { path: OLD_LOG.path, fingerprint: "f-log" }] } }]);
    expect(applied).toHaveTextContent("Removed 2 files, 40 kB.");
    expect(applied).toHaveTextContent("Partly done: 1 was skipped:");
    expect(screen.getAllByTestId("retention-removed").map((row) => within(row).getByText(/Expired|Already missing/).textContent)).toEqual(["Expired", "Already missing"]);
    const skip = within(screen.getByTestId("retention-skipped"));
    expect(skip.getByText(".nightshift/scheduled.log")).toBeInTheDocument();
    expect(skip.getByText("it changed after the preview")).toBeInTheDocument();
  });

  it("removes nothing while a shift is armed", async () => {
    stubFetch(({ url, method, body }) => {
      if (method === "POST") posts.push({ url, body });
      return url === BASE ? Response.json({ ...PREVIEW, armed: "night" }) : new Response(null, { status: 404 });
    });
    const catalog = start();
    expect(await screen.findByTestId("retention-armed")).toHaveTextContent(`Shift ${leftToRight("night")} is running`);
    await userEvent.click(screen.getByRole("button", { name: "Approve all" }));
    expect(screen.getByRole("button", { name: "Remove approved" })).toBeDisabled();
    expect((await catalog.execute({ key: "retention.apply", args: { projectId: "p1", paths: [OLD_SHIFT.path] }, idempotencyKey: "armed-apply" })).status).not.toBe("executed");
    expect(posts).toEqual([]);
  });

  it("keeps the typed folder and says why when the export was refused", async () => {
    const why = "an export inside .nightshift/ could be removed with what it keeps";
    stubFetch(({ url, method }) => {
      if (method === "POST") return Response.json({ error: ERROR_CODES.nsRefused, detail: why }, { status: 409 });
      return url === BASE ? Response.json(PREVIEW) : new Response(null, { status: 404 });
    });
    start();
    await screen.findAllByTestId("retention-candidate");
    await userEvent.click(screen.getByRole("button", { name: "Export and restore" }));
    const folder = await screen.findByRole("textbox", { name: "Folder for the archive" });
    await userEvent.type(folder, "~/exports{Enter}");
    expect(await screen.findByText(`Nightshift did not do that. ${why}`)).toBeInTheDocument();
    expect(folder).toHaveValue("~/exports");
  });

  it("shows a candidate exported before removal as recoverable", async () => {
    start();
    const before = await screen.findAllByTestId("retention-recoverable");
    await userEvent.click(screen.getByRole("button", { name: "Export and restore" }));
    expect(before.map((badge) => badge.textContent)).toEqual(["Not exported: removal cannot be undone", "Not exported: removal cannot be undone"]);
    const folder = await screen.findByRole("textbox", { name: "Folder for the archive" });
    // A folder that does not say where it is would be made in the project, where nobody looks for it.
    await userEvent.type(folder, "backups{Enter}");
    expect(folder).toBeInvalid();
    expect(screen.getByRole("button", { name: "Export" })).toBeDisabled();
    expect(posts).toEqual([]);
    await userEvent.clear(folder);
    await userEvent.type(folder, "/backups{Enter}");
    await waitFor(() => { expect(posts).toEqual([{ url: `${BASE}/export`, body: { dir: "/backups" } }]); });
    expect(await screen.findByTestId("retention-exported")).toHaveTextContent("Exported and verified 10 files./backups/harbor-retention.tar.gz");
    await waitFor(() => { expect(screen.getAllByTestId("retention-recoverable").map((badge) => badge.textContent)).toEqual(["Recoverable: exported first", "Recoverable: exported first"]); });
    expect(posts.some((post) => post.url === BASE)).toBe(false);
  });
});
