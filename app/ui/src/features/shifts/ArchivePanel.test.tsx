import type { DeliverySummary, FiledShift, ProjectHistory, UsageTotals } from "@contracts/history";
import { SHIFT_PLACES } from "@contracts/shifts";
import { i18n } from "@core/i18n";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ArchivePanel } from "./ArchivePanel";

const TOTALS: UsageTotals = { workingSeconds: 60, pausedSeconds: null, pauses: [], input: 1, cacheWrite: null, cacheRead: null, output: 1, reasoning: null };
const filed = (folder: string, title: string) => emptyShift(`${folder}~${folder}`, { place: SHIFT_PLACES.filed, archive: folder, filedOn: "2026-12-01", title, ticked: 1 });
const summary = (folder: string, missing: string[] = [], records: string | null = `${folder}~${folder}`): DeliverySummary => ({
  folder, path: `.nightshift/archive/history/shifts/${folder}.md`, title: folder, usage: null, records, completed: 1, covered: 1 - missing.length, missing, items: [{ number: 1, id: "aa11", title: "Done", outcome: "It is in.", verification: "Checked.", limitations: null, decisions: null, references: null }],
});
const entry = (folder: string, records: string | null): FiledShift => ({
  folder, records, title: folder, version: null, objective: null, contracts: null, verification: null, sources: null, limits: null, hostLine: null, host: null, shiftId: null, workTarget: null, branch: null, base: null, outcome: "It is in.", evidence: null, commits: null, duration: null, usage: null, ending: null, openItems: null, earlier: null, recordGaps: null,
});
const historyOf = (summaries: DeliverySummary[], entries: FiledShift[] = []): ProjectHistory => ({
  projectId: "p1", name: "harbor", indexPath: ".nightshift/archive/history-index.md", entries, summaries, condensed: summaries.length === 0 ? null : "history", subjects: [],
  usage: { total: TOTALS, byProject: [], byShift: [], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] },
});
const recordsOf = (folder: string, bytes: number) => ({ folder, path: `/w/.nightshift/archive/${folder}`, fingerprint: `fp-${folder}`, tracked: false, bytes, freed: { least: bytes, most: bytes }, contents: [`/w/.nightshift/archive/${folder}/contract.md`, `/w/.nightshift/archive/${folder}/receipts/01-done-aa11.md`] });
const logOf = (folder: string, bytes: number) => ({ folder, path: `/w/.nightshift/archive/${folder}/agents/builder/runtime/worker-output.log`, fingerprint: `fp-log-${folder}`, tracked: false, bytes, freed: { least: bytes, most: bytes }, contents: [`/w/.nightshift/archive/${folder}/agents/builder/runtime/worker-output.log`] });
const preview = (candidates: readonly object[], armed: string | null = null) => ({ armed, candidates, protected: [] });

const openArchive = () => {
  renderWithProviders(<MemoryRouter><ArchivePanel projectId="p1" /></MemoryRouter>);
};

describe("an archived shift's card", () => {
  afterEach(async () => {
    vi.unstubAllGlobals();
    await i18n.changeLanguage("en");
  });

  it("says a full summary is there, names the room the records free, and deletes only after the person says yes", async () => {
    const sent: unknown[] = [];
    let recordsGone = false;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push(body);
        recordsGone = true;
        return Response.json({ removed: [{ path: "/w/.nightshift/archive/night", freed: { least: 2400, most: 2400 }, missing: false }], skipped: [], failed: [] });
      }
      if (url.includes("/history")) return Response.json(historyOf([summary("night", [], recordsGone ? null : "night~night")], [entry("night", recordsGone ? null : "night~night")]));
      if (url.includes("/shifts") && !url.includes("/history")) return Response.json({ projectId: "p1", shifts: recordsGone ? [] : [filed("night", "Night")] });
      if (url.includes("logs=")) return Response.json(preview(recordsGone ? [] : [logOf("night", 5000)]));
      if (url.includes("shift=")) return Response.json(preview(recordsGone ? [] : [recordsOf("night", 2400)]));
      return Response.json(preview(recordsGone ? [] : [recordsOf("night", 2400)]));
    });
    openArchive();
    const card = within(await screen.findByTestId("shift-card"));
    expect(await card.findByTestId("summarized")).toHaveTextContent("Summarized");
    expect(await card.findByTestId("records-tip")).toHaveTextContent("2.4 kB");
    expect(card.getByRole("button", { name: "Delete records" })).toBeInTheDocument();
    await userEvent.click(card.getByTestId("summarized"));
    expect(await screen.findByTestId("delivery-summary")).toHaveTextContent("It is in.");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(card.getByRole("button", { name: "Delete records" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByTestId("originals-files")).toHaveTextContent("night/contract.md");
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Cancel" }));
    expect(sent).toEqual([]);
    await userEvent.click(card.getByRole("button", { name: "Delete records" }));
    const again = within(await screen.findByRole("dialog"));
    await again.findByTestId("originals-files");
    await userEvent.click(again.getByRole("button", { name: "Delete these files" }));
    await vi.waitFor(() => { expect(sent).toEqual([{ condensed: true, shift: "night", approved: [{ path: "/w/.nightshift/archive/night", fingerprint: "fp-night" }] }]); });
    expect(await screen.findByTestId("records-deleted")).toHaveTextContent("Records deleted, summary kept");
    await userEvent.click(screen.getByRole("button", { name: "Open the summary" }));
    expect(await screen.findByTestId("delivery-summary")).toHaveTextContent("It is in.");
  });

  it("names the item a summary leaves out, and offers no delete of the records", async () => {
    stubFetch(({ url }) => {
      if (url.includes("/history")) return Response.json(historyOf([summary("dusk", ["2. Dim the lamp."])], [entry("dusk", "dusk~dusk")]));
      if (url.includes("/shifts")) return Response.json({ projectId: "p1", shifts: [filed("dusk", "Dusk")] });
      if (url.includes("logs=")) return Response.json(preview([logOf("dusk", 1200)]));
      return Response.json(preview([]));
    });
    openArchive();
    const card = within(await screen.findByTestId("shift-card"));
    expect(await card.findByTestId("summarized")).toHaveTextContent("Summarized");
    expect(await card.findByTestId("summary-missing")).toHaveTextContent("2. Dim the lamp.");
    expect(card.queryByRole("button", { name: "Delete records" })).toBeNull();
    expect(card.queryByTestId("records-tip")).toBeNull();
  });

  it("deletes only the logs the person confirmed, and leaves the written records", async () => {
    const sent: unknown[] = [];
    let logsGone = false;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push(body);
        logsGone = true;
        return Response.json({ removed: [{ path: "/w/.nightshift/archive/night/agents/builder/runtime/worker-output.log", freed: { least: 5000, most: 5000 }, missing: false }], skipped: [], failed: [] });
      }
      if (url.includes("/history")) return Response.json(historyOf([], [entry("night", "night~night")]));
      if (url.includes("/shifts")) return Response.json({ projectId: "p1", shifts: [filed("night", "Night")] });
      if (url.includes("logs=")) return Response.json(preview(logsGone ? [] : [logOf("night", 5000)]));
      return Response.json(preview([]));
    });
    openArchive();
    const card = within(await screen.findByTestId("shift-card"));
    expect(card.queryByTestId("summarized")).toBeNull();
    expect(await card.findByTestId("logs-tip")).toHaveTextContent("5 kB");
    await userEvent.click(card.getByRole("button", { name: "Delete logs" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByTestId("originals-files")).toHaveTextContent("worker-output.log");
    expect(dialog.getByTestId("originals-files")).not.toHaveTextContent("contract.md");
    expect(dialog.getByTestId("originals-files")).not.toHaveTextContent("receipts");
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Delete these files" }));
    await vi.waitFor(() => { expect(sent).toEqual([{ logs: true, shift: "night", approved: [{ path: "/w/.nightshift/archive/night/agents/builder/runtime/worker-output.log", fingerprint: "fp-log-night" }] }]); });
    expect(await dialog.findByTestId("originals-outcome")).toHaveTextContent("night/agents/builder/runtime/worker-output.log");
    expect(dialog.queryByTestId("original-kept")).toBeNull();
    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(screen.getByTestId("shift-card")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete logs" })).toBeNull();
  });

  it("says why an original stays in the reader's language, a reason inside a reason too", async () => {
    await i18n.changeLanguage("ru");
    const words = { key: "keptWithShift", values: { shift: "night", why: { key: "keptOpenWork", values: {} } } };
    stubFetch(({ url }) => {
      if (url.includes("/history")) return Response.json(historyOf([summary("night")], [entry("night", "night~night")]));
      if (url.includes("/shifts")) return Response.json({ projectId: "p1", shifts: [filed("night", "Night")] });
      if (url.includes("logs=")) return Response.json(preview([]));
      if (url.includes("shift=")) return Response.json({ armed: null, candidates: [], protected: [{ folder: "night", path: "/w/.nightshift/archive/night", category: "filedShifts", why: "active", detail: "its filed shift night: it holds open work", words }] });
      return Response.json(preview([]));
    });
    openArchive();
    const card = within(await screen.findByTestId("shift-card"));
    expect(await card.findByTestId("summarized")).toBeInTheDocument();
    await userEvent.click(await card.findByRole("button", { name: "Удалить записи" }));
    const kept = await screen.findByTestId("original-kept");
    expect(kept).toHaveTextContent("Здесь есть незаконченная работа.");
    expect(kept).not.toHaveTextContent("it holds open work");
  });

  it("names the shift that runs by its title, and lets nothing be deleted until it ends", async () => {
    stubFetch(({ url }) => {
      if (url.includes("/history")) return Response.json(historyOf([summary("night")], [entry("night", "night~night")]));
      if (url.endsWith("/shifts")) return Response.json({ projectId: "p1", shifts: [filed("night", "Night"), emptyShift("2026-12-20-shift-1", { title: "Tidy the logs" })] });
      if (url.includes("logs=")) return Response.json(preview([logOf("night", 5000)]));
      if (url.includes("shift=")) return Response.json(preview([recordsOf("night", 2400)], "2026-12-20-shift-1"));
      return Response.json(preview([recordsOf("night", 2400)]));
    });
    openArchive();
    const card = within(await screen.findByTestId("shift-card"));
    await userEvent.click(await card.findByRole("button", { name: "Delete records" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByText(/"Tidy the logs" is running/)).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Delete these files" })).toBeDisabled();
  });
});
