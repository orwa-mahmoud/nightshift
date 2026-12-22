import { describe, expect, it } from "vitest";
import { fencedBlock, joinHeading, joinSections, splitHeading, splitSections } from "./sections";

const SHIFT = [
  "",
  "## When to use",
  "",
  "Use when the docs drift.",
  "",
  "## Item",
  "",
  "```text",
  "- [ ] **Docs pass.**",
  "  ## not a section, inside the fence",
  "```",
  "",
].join("\n");

describe("an entry's sections", () => {
  it("gives the text back exactly when nothing changed, a heading inside a fence included", () => {
    const parts = splitSections(SHIFT);
    expect(parts.sections.map((section) => section.heading)).toEqual(["When to use", "Item"]);
    expect(joinSections(parts)).toBe(SHIFT);
  });

  it("writes an edited section back under its heading and leaves the others as they were", () => {
    const parts = splitSections(SHIFT);
    const edited = { ...parts, sections: parts.sections.map((section) => (section.heading === "When to use" ? { ...section, body: "\nUse when the docs drift or break.\n" } : section)) };
    const text = joinSections(edited);
    expect(text).toContain("## When to use\n\nUse when the docs drift or break.\n");
    expect(splitSections(text).sections[1]?.body).toBe(parts.sections[1]?.body);
  });

  it("reads the ready item from its fence", () => {
    const item = splitSections(SHIFT).sections[1]?.body ?? "";
    expect(fencedBlock(item)).toBe("- [ ] **Docs pass.**\n  ## not a section, inside the fence");
  });

  it("takes an entry's heading line out for the form and puts one back", () => {
    const text = "<!-- note -->\n# Go — go.mod\n\n## Detect\n\nMatch: stack\n";
    const split = splitHeading(text);
    expect(split).toEqual({ before: "<!-- note -->", after: "\n## Detect\n\nMatch: stack\n" });
    expect(joinHeading(split, "Golang")).toBe("<!-- note -->\n# Golang\n\n## Detect\n\nMatch: stack\n");
    expect(joinHeading(splitHeading("# Only\nbody"), "New")).toBe("# New\nbody");
    expect(splitHeading("no heading")).toEqual({ before: "", after: "no heading" });
  });
});
