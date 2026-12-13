import type { FiledShift } from "@contracts/history";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import morning from "../../../../fixtures/harbor/.nightshift/archive/2026-11-18/runs/export-notes/receipts/morning-2026-11-18-a11ce001e9701101.md?raw";
import { renderWithProviders } from "../../../test/render";
import { logEntries } from "./ShiftLogView";
import { HistoryEntryCards, SummaryCards } from "./SummaryCards";

const ENTRY: FiledShift = {
  folder: "2026-11-18",
  title: "Export notes to a folder",
  version: "0.53.0",
  objective: "Export notes to a folder",
  contracts: "w1ex n2co",
  verification: "fast",
  sources: null,
  limits: "4h, no elevation",
  hostLine: null,
  host: "claude",
  shiftId: "a11ce001e9701101",
  workTarget: "harbor, repository",
  branch: "shift/export-notes",
  base: null,
  outcome: "2/2 ticked",
  evidence: "2026-11-18/runs/export-notes/receipts/morning-2026-11-18-a11ce001e9701101.md",
  commits: "2, tip 2222222",
  duration: "2026-11-18T02:00:00Z → 2026-11-18T04:20:00Z",
  usage: "1h 45m working",
  ending: "done",
  openItems: "none",
  earlier: null,
  recordGaps: null,
};

describe("summary cards", () => {
  it("sets a morning page out as one card a section, its facts as facts and its receipts as links", async () => {
    const opened: string[] = [];
    renderWithProviders(<SummaryCards markdown={morning} context={{ link: (href) => (href.endsWith("README.md") ? null : { onClick: () => opened.push(href) }) }} />);
    const cards = await screen.findByTestId("summary-cards");
    const sections = [...cards.querySelectorAll<HTMLElement>(":scope > [data-part]")];
    expect(sections.map((section) => [section.getAttribute("aria-label"), section.getAttribute("data-part")])).toEqual([
      ["Summary", "summary"],
      ["How it ended", "facts"],
      ["Time and tokens", "text"],
      ["Items", "text"],
      ["Interruptions", "text"],
      ["Decisions for you", "text"],
    ]);
    const ended = within(screen.getByRole("region", { name: "How it ended" }));
    expect(ended.getByText("Ending").nextElementSibling).toHaveTextContent("done");
    expect(ended.getByText("Items").nextElementSibling).toHaveTextContent("2 ticked, 0 open");
    expect(within(screen.getByRole("region", { name: "Time and tokens" })).getByRole("cell", { name: "cache read" })).toBeInTheDocument();
    await userEvent.click(within(screen.getByRole("region", { name: "Items" })).getByRole("button", { name: "2. Keep the column heading." }));
    expect(opened).toEqual(["./02-keep-the-column-heading-n2co.md"]);
    expect(cards.querySelector("pre")).toBeNull();
    for (const mark of ["## ", "| ---", "](./"]) expect(cards.textContent, mark).not.toContain(mark);
  });

  it("sets a history entry out as its groups, leaving out what the record does not state", async () => {
    renderWithProviders(<HistoryEntryCards entry={ENTRY} />);
    const entry = await screen.findByTestId("history-entry");
    expect([...entry.querySelectorAll(":scope > [data-part]")].map((part) => part.getAttribute("data-part"))).toEqual(["outcome", "work", "place"]);
    const outcome = within(screen.getByRole("region", { name: "How it ended" }));
    expect(outcome.getByText("Outcome").nextElementSibling).toHaveTextContent("2/2 ticked");
    expect(outcome.getByText("Took").nextElementSibling?.textContent).toMatch(/Nov 18, 2026.*→.*Nov 18, 2026/);
    expect(within(screen.getByRole("region", { name: "What it set out to do" })).queryByText("Sources")).toBeNull();
    expect(entry).toHaveTextContent("Version 0.53.0");
  });
});

describe("a shift log's lines as moments", () => {
  it("reads each timed line as a moment and keeps an untimed line with the moment above it", () => {
    expect(
      logEntries(["# Shift log", "", "- 2026-11-18 06:00 (UTC+04:00) · shift started · run export-notes · 2 items", "2026-11-18 07:10 (UTC+04:00) · watchman: standing by", "  the limit resets at 08:00", "A line with no time", "2026-11-18T08:20:00Z - shift ended"]),
    ).toEqual([
      { at: "2026-11-18 06:00 (UTC+04:00)", what: "shift started", more: ["run export-notes", "2 items"] },
      { at: "2026-11-18 07:10 (UTC+04:00)", what: "watchman: standing by", more: ["the limit resets at 08:00"] },
      { at: null, what: "A line with no time", more: [] },
      { at: "2026-11-18T08:20:00Z", what: "shift ended", more: [] },
    ]);
  });
});
