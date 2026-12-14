import { describe, expect, it } from "vitest";
import { exampleOf } from "./example";

const ENTRY = "# Tidy — logs\n\n## When to use\n\nWhen logs pile up.\n\n## Item\n\n```text\n- [ ] **Tidy the logs.**\n```\n";

describe("an entry's example", () => {
  it("is its own Example section first, then a ready entry's item, then its first section", () => {
    const shifts = { name: "shifts", ready: true };
    expect(exampleOf(`${ENTRY}\n## Example\n\nA filled receipt.\n`, shifts)).toEqual({ kind: "example", heading: "Example", markdown: "A filled receipt." });
    expect(exampleOf(ENTRY, shifts)).toEqual({ kind: "item", heading: "Item", markdown: "- [ ] **Tidy the logs.**" });
    expect(exampleOf(ENTRY, { name: "edge-cases", ready: false })).toEqual({ kind: "section", heading: "When to use", markdown: "When logs pile up." });
    expect(exampleOf("# Bare\n", { name: "edge-cases", ready: false })).toBeNull();
  });

  it("shows a gate entry's item gate rather than how its stack is detected", () => {
    const gate = "# Python — pyproject\n\n## Detect\n\n`pyproject.toml`\n\nMatch: stack\n\n## Item gate\n\n`ruff` + `pytest`\n";
    expect(exampleOf(gate, { name: "gates", ready: false })).toEqual({ kind: "section", heading: "Item gate", markdown: "`ruff` + `pytest`" });
  });
});
