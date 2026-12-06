import { describe, expect, it } from "vitest";
import { PROJECT_STATES } from "../../../contracts/projects.js";
import type { HistoryRecords } from "./history-service.js";
import { HistoryService } from "./history-service.js";

const records: HistoryRecords = {
  read() {
    return Promise.resolve({
      indexText: "## 2026-01-01 — A filed shift (0.1.0)\nusage: 1m working, input 3, output 1\nending: done\n",
      subjects: [{ name: "notes", text: "Kept.\n" }],
      runs: [
        {
          name: "filed",
          filed: true,
          member: "mina",
          lines: ["shift 1 2 60 3 1 ticked cw=1 cr=2 rea=1 paused=0 host=claude/claude-sonnet run=filed"],
        },
      ],
    });
  },
};

const service = new HistoryService(
  {
    list: () => ({
      listPath: "/tmp/projects.md",
      projects: [
        { id: "harbor", name: "harbor", path: "/projects/harbor", state: PROJECT_STATES.ready },
        { id: "plain", name: "plain", path: "/projects/plain", state: PROJECT_STATES.notSetUp },
      ],
    }),
  },
  records,
);

describe("history service", () => {
  it("reads a ready project's index and session lines", async () => {
    const history = await service.project("harbor");
    expect(history?.entries[0]).toMatchObject({ title: "A filed shift", shiftId: null, usage: "1m working, input 3, output 1" });
    expect(history?.subjects).toEqual([{ name: "notes", text: "Kept.\n" }]);
    expect(history?.usage.total).toMatchObject({ workingSeconds: 60, input: 3, output: 1, cacheWrite: 1 });
    expect(history?.usage.byRun).toEqual([
      expect.objectContaining({ run: "filed", filed: true, teammate: "mina" }),
    ]);
    const overview = await service.overview();
    expect(overview.byProject).toEqual([expect.objectContaining({ projectId: "harbor", name: "harbor" })]);
  });

  it("returns an empty history for a project that is not set up, and nothing for an unknown id", async () => {
    const plain = await service.project("plain");
    expect(plain).toMatchObject({ projectId: "plain", entries: [], condensed: null, subjects: [] });
    expect(plain?.usage.byRun).toEqual([]);
    expect(await service.project("missing")).toBeUndefined();
  });
});
