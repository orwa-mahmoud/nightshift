import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { acpOptions, elicitationBody, elicitationQuestions, parseAntigravityLine, permissionBody, permissionTool } from "./antigravity-acp.js";

const read = (name: string): string => fileURLToPath(new URL(`../../../fixtures/chat/${name}`, import.meta.url));
const lines = (name: string): string[] => readFileSync(read(name), "utf8").split("\n").filter((line) => line.trim() !== "");

describe("Antigravity's protocol", () => {
  it("reads a recorded reply as text and ignores the session title", () => {
    const [title, hello, rest] = lines("antigravity-hello.jsonl");
    expect(parseAntigravityLine(title ?? "").events).toEqual([]);
    expect(parseAntigravityLine(hello ?? "").events).toEqual([{ kind: "text-delta", text: "hello" }]);
    expect(parseAntigravityLine(rest ?? "").events).toEqual([{ kind: "text-delta", text: " from the recording" }]);
    expect(parseAntigravityLine('{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}')).toEqual({
      events: [
        { kind: "turn-end", isError: false, text: "" },
        { kind: "state", state: "idle" },
      ],
      turnEnded: true,
    });
    expect(parseAntigravityLine("not json").events[0]).toMatchObject({ kind: "error" });
  });

  it("turns a recorded permission into the person's allow or refusal", () => {
    const request = lines("antigravity-permission.jsonl").at(-1) ?? "";
    const params = (JSON.parse(request) as { params: unknown }).params;
    expect(permissionTool(params)).toEqual({ name: "write_file", input: { Content: "ping", Overwrite: true, Path: "/work/project/note.txt" } });
    const options = acpOptions(params);
    expect(permissionBody({ behavior: "allow" }, options)).toEqual({ outcome: { outcome: "selected", optionId: "allow" } });
    expect(permissionBody({ behavior: "deny", message: "not now" }, options)).toEqual({ outcome: { outcome: "selected", optionId: "deny" } });
    expect(permissionBody({ behavior: "allow" }, [])).toEqual({ outcome: { outcome: "cancelled" } });
  });

  it("turns a recorded question into the form's own answer values", () => {
    const params = (JSON.parse(lines("antigravity-question.jsonl")[0] ?? "") as { params: unknown }).params;
    expect(elicitationQuestions(params).map((question) => question.question)).toEqual(["Which color do you prefer?"]);
    expect(elicitationBody(params, { behavior: "allow", updatedInput: { answers: { "Which color do you prefer?": "Red" } } })).toEqual({
      action: "accept",
      content: { q1: "1" },
    });
    expect(elicitationBody(params, { behavior: "allow", updatedInput: { answers: { "Which color do you prefer?": "purple" } } })).toEqual({
      action: "accept",
      content: { q1_other: "purple" },
    });
    expect(elicitationBody(params, { behavior: "deny", message: "No." })).toEqual({ action: "decline" });
  });
});
