import { describe, expect, it } from "vitest";
import { askResult, isOwnCatalogTool, permissionResult, readAskQuestions, withInstructions } from "./cursor-acp.js";

const options = [
  { optionId: "allow-once", kind: "allow_once" },
  { optionId: "allow-always", kind: "allow_always" },
  { optionId: "reject-once", kind: "reject_once" },
];

describe("Cursor's permission and question replies", () => {
  it("allows once, and refuses once, because the screen has no standing allow", () => {
    expect(permissionResult(options, "allow")).toEqual({ outcome: { outcome: "selected", optionId: "allow-once" } });
    expect(permissionResult(options, "deny")).toEqual({ outcome: { outcome: "selected", optionId: "reject-once" } });
    expect(permissionResult([], "allow")).toEqual({ outcome: { outcome: "cancelled" } });
  });

  it("returns the chosen option of a question, and cancels when the person declines", () => {
    const asked = readAskQuestions({
      title: "A file",
      questions: [{ id: "q1", prompt: "Which file?", options: [{ id: "note", label: "note.txt" }, { id: "other", label: "other.txt" }] }],
    });
    expect(asked?.questions).toEqual([{ id: "q1", prompt: "Which file?", options: [{ id: "note", label: "note.txt" }, { id: "other", label: "other.txt" }] }]);
    expect(askResult(asked?.questions ?? [], "allow", { "Which file?": "note.txt" })).toEqual({
      outcome: { outcome: "answered", answers: [{ questionId: "q1", selectedOptionIds: ["note"] }] },
    });
    expect(askResult(asked?.questions ?? [], "deny", undefined)).toEqual({ outcome: { outcome: "cancelled" } });
  });

  it("puts the session's purpose ahead of the first thing the person says", () => {
    expect(withInstructions("write note.txt", "Act only on this project.")).toBe("Act only on this project.\n\nwrite note.txt");
  });

  it("knows a request for the app's own catalog tools, and nothing else", () => {
    expect(isOwnCatalogTool({ tool: "nightshift-catalog: catalog", input: {}, options: [] })).toBe(true);
    expect(isOwnCatalogTool({ tool: "nightshift-execute: execute", input: {}, options: [] })).toBe(true);
    expect(isOwnCatalogTool({ tool: "Write note.txt", input: {}, options: [] })).toBe(false);
    expect(isOwnCatalogTool({ tool: "other-execute: execute", input: {}, options: [] })).toBe(false);
  });
});
