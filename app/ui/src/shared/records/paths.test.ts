import { describe, expect, it } from "vitest";
import { recordFilePath, recordLinks } from "./paths";

describe("a link in a record kept outside the project", () => {
  it("opens the other record by its full path, as one part of the address", () => {
    const links = recordLinks("p1", "/notes/night/plans/export/plan.md");
    expect(links.link?.("../import/plan.md")).toEqual({ file: { projectId: "p1", path: "/notes/night/plans/import/plan.md" } });
    expect(recordFilePath("p1", "/notes/night/plans/import/plan.md")).toBe("/api/projects/p1/record-files/%2Fnotes%2Fnight%2Fplans%2Fimport%2Fplan.md");
  });
});
