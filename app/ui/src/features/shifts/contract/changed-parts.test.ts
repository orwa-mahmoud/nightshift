import { describe, expect, it } from "vitest";
import { changedParts } from "./changed-parts";

describe("the parts of a contract one change touched", () => {
  it("names only the sections that were written, added or taken out", () => {
    const before = "Work at night.\n\n## Done\n\n- It runs.\n\n## Style\n\nShort.\n";
    const after = "Work at night.\n\n## Done\n\n- It runs, and is tried.\n\n## Safety\n\nAsk first.\n";
    expect(changedParts(before, after)).toEqual([
      { heading: "Done", before: "- It runs.", after: "- It runs, and is tried." },
      { heading: "Safety", before: "", after: "Ask first." },
      { heading: "Style", before: "Short.", after: "" },
    ]);
  });

  it("keeps a heading inside a code block with the section it is in", () => {
    const text = (last: string) => `## Notes\n\n\`\`\`\n## not a section\n\`\`\`\n\n${last}\n`;
    expect(changedParts(text("One."), text("Two."))).toEqual([{ heading: "Notes", before: "```\n## not a section\n```\n\nOne.", after: "```\n## not a section\n```\n\nTwo." }]);
  });

  it("names nothing when the sections only changed places", () => {
    expect(changedParts("## A\n\n1\n\n## B\n\n2\n", "## B\n\n2\n\n## A\n\n1\n")).toEqual([]);
  });
});
