import { ERROR_CODES } from "@contracts/api";
import { APPROVAL_POLICIES } from "@contracts/catalog";
import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionPreview } from "@contracts/health";
import { leftToRight } from "@core/direction";
import { formatSpan } from "@core/span";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { pathInProject } from "@shared/projects/path-in-project";
import { Retention } from "./Retention";

const ROOT = "/work/harbor";
const KB = 1000;
const BASE = "/api/projects/p1/maintenance/retention";

const OLD_SHIFT: RetentionCandidate = {
  path: `${ROOT}/.nightshift/archive/2026-09-01`,
  folder: "2026-09-01",
  category: "filedShifts",
  rule: "archiveDays=90",
  dependencies: [],
  reason: "103 days old; archiveDays keeps 90 days",
  reasonWords: [{ key: "pastAge", values: { days: "103", policy: "archiveDays", keeps: "90" } }],
  bytes: 40 * KB,
  freed: { least: 40 * KB, most: 40 * KB },
  files: 9, contents: [],
  ageDays: 103,
  ageFrom: "ended",
  fingerprint: "f-shift",
  tracked: true,
  trackedIn: ["the receipts repository"],
  collaborators: "tracked in the receipts repository, which has a remote: other clones keep it",
  collaboratorWords: [{ key: "gitTrackedShared", values: { repository: { key: "repositoryReceipts", values: {} } } }],
  exported: false,
  exportedTo: null,
};

const OLD_LOG: RetentionCandidate = {
  path: `${ROOT}/.nightshift/scheduled.log`,
  folder: null,
  category: "runtimeLogs",
  rule: "runtimeLogDays=14, policies[0].maxCount=3",
  dependencies: [`${ROOT}/.nightshift/history/index.md`],
  reason: "a reason this app has no wording for",
  reasonWords: [{ key: "fromALaterCore", values: {} }],
  bytes: 2 * KB,
  freed: { least: 2 * KB, most: 2 * KB },
  files: 1, contents: [],
  ageDays: 30,
  ageFrom: "modified",
  fingerprint: "f-log",
  tracked: false,
  trackedIn: [],
  collaborators: "not tracked in Git: no other clone has it",
  collaboratorWords: [{ key: "gitUntracked", values: {} }],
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
  problems: ["retention.archiveDays is soon, not a whole number of days; it keeps everything"],
  problemWords: [{ key: "rulesDays", values: { setting: "retention.archiveDays", value: "soon" } }],
  candidates: [OLD_SHIFT, OLD_LOG],
  protected: [
    { path: `${ROOT}/.nightshift/archive/2026-08-01`, folder: "2026-08-01", category: "filedShifts", why: "signed", detail: "a sentence this app has no wording for", words: { key: "fromALaterCore", values: {} } },
    { path: `${ROOT}/.nightshift/shifts/night`, folder: null, category: "receipts", why: "active", detail: "it holds open work", words: { key: "keptOpenWork", values: {} } },
  ],
  excluded: [],
  skipped: [{ path: `${ROOT}/.nightshift/archive/not-a-shift`, reason: "a link: retention never follows one", words: { key: "unreadLink", values: {} } }],
  missing: [
    { from: `${ROOT}/.nightshift/history/index.md`, to: `${ROOT}/.nightshift/archive/2026-06-01`, expiredOn: "2026-11-02" },
    { from: `${ROOT}/.nightshift/history/index.md`, to: `${ROOT}/.nightshift/archive/2026-06-09/evidence.png`, expiredOn: null },
  ],
};

const APPLIED: RetentionApplied = {
  removed: [
    { path: OLD_SHIFT.path, freed: OLD_SHIFT.freed, missing: false },
    { path: `${ROOT}/.nightshift/archive/2026-09-02/evidence.png`, freed: { least: 0, most: 0 }, missing: true },
  ],
  skipped: [{ path: OLD_LOG.path, reason: "it changed since the preview", words: { key: "leftChanged", values: {} } }],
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
    expect(screen.getByTestId("retention-problem")).toHaveTextContent(`${leftToRight("retention.archiveDays")} is ${leftToRight("soon")}, not a whole number of days, so it keeps everything.`);
    const shift = within(candidates[0] ?? document.body);
    expect(shift.getByText("Your setting for archived shifts: kept for 90 days, and it is older.")).toBeInTheDocument();
    expect(shift.getByTestId("retention-age")).toHaveTextContent("103 days since its shift ended");
    expect(shift.getByTestId("retention-tracked")).toHaveTextContent("Tracked in Git (the receipts repository): removing it here does not remove it from Git history or from other clones. It leaves the clones only when somebody commits the removal and they pull it. Nightshift never commits it.");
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

  it("says why a candidate can go when its rule is one this app does not know", async () => {
    const byLaterRule: RetentionCandidate = { ...OLD_SHIFT, rule: "seasonDays=90" };
    const unworded: RetentionCandidate = { ...OLD_LOG, rule: "seasonDays=90" };
    stubFetch(({ url }) => (url === BASE ? Response.json({ ...PREVIEW, candidates: [byLaterRule, unworded] }) : new Response(null, { status: 404 })));
    start();
    await screen.findAllByTestId("retention-candidate");
    expect(screen.getAllByTestId("retention-reason").map((line) => line.textContent)).toEqual([
      `Its age in days is ${leftToRight("103")}, and ${leftToRight("archiveDays")} keeps ${leftToRight("90")}.`,
      "a reason this app has no wording for",
    ]);
  });

  it("applies exactly the candidates the person approved from the preview", async () => {
    start();
    await screen.findAllByTestId("retention-candidate");
    expect(screen.getByRole("button", { name: "Remove approved" })).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: `Approve ${leftToRight(".nightshift/archive/2026-09-01")}` }));
    await userEvent.click(screen.getByRole("button", { name: "Remove approved" }));
    const confirm = await screen.findByRole("dialog", { name: "Remove 1 approved item and free 40 kB?" });
    expect(within(confirm).getByTestId("retention-confirm-unrecoverable")).toHaveTextContent("1 of them was not exported");
    expect(posts).toEqual([]);
    await userEvent.click(within(confirm).getByRole("button", { name: "Remove them" }));
    await waitFor(() => { expect(posts).toEqual([{ url: BASE, body: { approved: [{ path: OLD_SHIFT.path, fingerprint: "f-shift" }] } }]); });
  });

  it("removes a candidate that changed since the first try by what it holds now", async () => {
    let fingerprint = "f-log";
    stubFetch(({ url, method, body }) => {
      if (url !== BASE) return new Response(null, { status: 404 });
      if (method !== "POST") return Response.json({ ...PREVIEW, candidates: [{ ...OLD_LOG, fingerprint }] });
      posts.push({ url, body });
      fingerprint = "f-log-now";
      return Response.json(APPLIED);
    });
    start();
    const remove = async () => {
      await userEvent.click(await screen.findByRole("button", { name: "Approve all" }));
      await waitFor(() => { expect(screen.getByRole("button", { name: "Remove approved" })).toBeEnabled(); });
      await userEvent.click(screen.getByRole("button", { name: "Remove approved" }));
      await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove them" }));
    };
    await remove();
    await screen.findByTestId("retention-applied");
    await remove();
    await waitFor(() => { expect(posts).toHaveLength(2); });
    expect(posts[1]?.body).toEqual({ approved: [{ path: OLD_LOG.path, fingerprint: "f-log-now" }] });
  });

  it("exports a candidate that changed since the last read by what it holds now", async () => {
    let fingerprint = "f-log";
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return url === BASE ? Response.json({ ...PREVIEW, candidates: [{ ...OLD_LOG, fingerprint }] }) : new Response(null, { status: 404 });
      posts.push({ url, body });
      fingerprint = "f-log-now";
      return Response.json(EXPORTED);
    });
    const catalog = start();
    await screen.findByTestId("retention-candidate");
    const send = () => act(() => catalog.execute(clickCall("retention.export", { projectId: "p1", dir: "/backups", paths: [OLD_LOG.path] })));
    await send();
    await send();
    expect(posts.map(({ body }) => body)).toEqual(["f-log", "f-log-now"].map((held) => ({ dir: "/backups", approved: [{ path: OLD_LOG.path, fingerprint: held }] })));
  });

  it("shows why each protected item is kept, and after an apply each skip with its reason and expiry told from missing evidence", async () => {
    start();
    const kept = await screen.findAllByTestId("retention-protected");
    expect(within(kept[0] ?? document.body).getByText("It is needed to verify a signed action.")).toBeInTheDocument();
    expect(within(kept[0] ?? document.body).getByText("a sentence this app has no wording for")).toBeInTheDocument();
    expect(within(kept[1] ?? document.body).getByText("It belongs to an active shift.")).toBeInTheDocument();
    expect(within(kept[1] ?? document.body).getByText("It holds open work.")).toBeInTheDocument();
    expect(within(screen.getByTestId("retention-unread")).getByText("It is a link, and links are never followed.")).toBeInTheDocument();
    expect(screen.getAllByTestId("retention-missing").map((row) => within(row).getByText(/Expired by|Missing/).textContent)).toEqual([`Expired by retention on ${formatSpan("en", "2026-11-02")}.`, "Missing: retention never expired it."]);
    await userEvent.click(screen.getByRole("button", { name: "Approve all" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove approved" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove them" }));
    const applied = await screen.findByTestId("retention-applied");
    expect(posts).toEqual([{ url: BASE, body: { approved: [{ path: OLD_SHIFT.path, fingerprint: "f-shift" }, { path: OLD_LOG.path, fingerprint: "f-log" }] } }]);
    expect(applied).toHaveTextContent("Removed 2 files, which freed 40 kB.");
    expect(applied).toHaveTextContent("Partly done: 1 was skipped:");
    expect(screen.getAllByTestId("retention-removed").map((row) => within(row).getByText(/Expired|Already missing/).textContent)).toEqual(["Expired", "Already missing"]);
    const skip = within(screen.getByTestId("retention-skipped"));
    expect(skip.getByText(".nightshift/scheduled.log")).toBeInTheDocument();
    expect(skip.getByText(/^It changed after the list was shown/)).toBeInTheDocument();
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
