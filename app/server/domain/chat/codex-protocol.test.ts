import { describe, expect, it } from "vitest";
import { codexThreadRequest, parseCodexLine } from "./codex-protocol.js";

const thread = {
  cwd: "/work/project",
  model: "gpt-test",
  resumeThreadId: null,
  mcpUrl: "http://127.0.0.1:9/api/mcp/sessions/s1",
  instructions: "Be helpful.",
};

describe("Codex app-server messages", () => {
  it("starts a thread with the session's tools, and resumes one without putting the token in the message", () => {
    const start = codexThreadRequest(2, thread);
    expect(start).toMatchObject({
      method: "thread/start",
      params: {
        cwd: "/work/project",
        model: "gpt-test",
        approvalPolicy: "untrusted",
        sandbox: "workspace-write",
        approvalsReviewer: "user",
        developerInstructions: "Be helpful.",
        config: { mcp_servers: { nightshift: { url: thread.mcpUrl, bearer_token_env_var: "NIGHTSHIFT_MCP_TOKEN" } } },
      },
    });
    expect(JSON.stringify(start)).not.toContain("secret-token");

    const resume = codexThreadRequest(2, { ...thread, model: null, resumeThreadId: "thread-9" });
    expect(resume.method).toBe("thread/resume");
    expect(resume.params).toMatchObject({ threadId: "thread-9", excludeTurns: true });
    expect(resume.params).not.toHaveProperty("model");
  });

  it("turns a command approval into the person's allow or decline", () => {
    const line = parseCodexLine(
      JSON.stringify({
        id: 7,
        method: "item/commandExecution/requestApproval",
        params: { itemId: "i", threadId: "t", turnId: "u", startedAtMs: 1, command: "printf ping > ping.txt", cwd: "/work/project", reason: "write the file" },
      }),
    );
    expect(line.ask).toMatchObject({ id: 7, tool: "command", input: { command: "printf ping > ping.txt", cwd: "/work/project", reason: "write the file" } });
    expect(line.ask?.resultFor({ behavior: "allow" })).toEqual({ result: { decision: "accept" } });
    expect(line.ask?.resultFor({ behavior: "deny", message: "no" })).toEqual({ result: { decision: "decline" } });
  });

  it("returns a question's chosen answer under the question's id", () => {
    const line = parseCodexLine(
      JSON.stringify({
        id: 8,
        method: "item/tool/requestUserInput",
        params: {
          isBlocking: true,
          itemId: "i",
          threadId: "t",
          turnId: "u",
          questions: [{ id: "q1", header: "Branch", question: "Which branch?", options: [{ label: "main", description: "trunk" }] }],
        },
      }),
    );
    expect(line.ask?.tool).toBe("AskUserQuestion");
    expect(line.ask?.input).toEqual({ questions: [{ question: "Which branch?", options: [{ label: "main" }] }] });
    expect(line.ask?.resultFor({ behavior: "allow", answers: { "Which branch?": "main" } })).toEqual({ result: { answers: { q1: { answers: ["main"] } } } });
  });

  it("reports a line that is not JSON, and a request it cannot answer", () => {
    const notJson: unknown = expect.stringContaining("not JSON");
    expect(parseCodexLine("not json").events).toEqual([{ kind: "error", message: notJson }]);
    expect(parseCodexLine(JSON.stringify({ id: 9, method: "item/tool/call", params: {} })).unsupportedRequestId).toBe(9);
    expect(
      parseCodexLine(
        JSON.stringify({
          method: "item/completed",
          params: { completedAtMs: 1, threadId: "t", turnId: "u", item: { id: "c1", type: "commandExecution", command: "ls", status: "failed", aggregatedOutput: "no" } },
        }),
      ).events,
    ).toEqual([{ kind: "tool-result", id: "c1", isError: true, text: "no" }]);
  });

  it("marks Codex's approval for a call to the app's own catalog, and no other MCP server's", () => {
    const ask = (serverName: string) =>
      parseCodexLine(
        JSON.stringify({ id: 7, method: "mcpServer/elicitation/request", params: { serverName, mode: "form", _meta: { codex_approval_kind: "mcp_tool_call" } } }),
      ).ask;
    expect(ask("nightshift")?.ownCatalogCall).toBe(true);
    expect(ask("github")?.ownCatalogCall).toBe(false);
  });

  it("answers with the decisions Codex offers, and names a command's own kind", () => {
    const ask = parseCodexLine(
      JSON.stringify({ id: 3, method: "item/commandExecution/requestApproval", params: { kind: "network", command: ["git", "push"], availableDecisions: ["acceptForSession", { cancel: {} }] } }),
    ).ask;
    expect(ask?.tool).toBe("network");
    expect(ask?.input).toEqual({ command: "git push" });
    expect(ask?.resultFor({ behavior: "allow" })).toEqual({ result: { decision: "acceptForSession" } });
    expect(ask?.resultFor({ behavior: "deny" })).toEqual({ result: { decision: "cancel" } });
  });

  it("answers the older approval requests with approved, or denied with the person's reason", () => {
    for (const method of ["execCommandApproval", "applyPatchApproval"]) {
      const ask = parseCodexLine(JSON.stringify({ id: 4, method, params: { command: "rm -rf build", fileChanges: { "a.txt": {} } } })).ask;
      expect(ask?.resultFor({ behavior: "allow" })).toEqual({ result: { decision: "approved" } });
      expect(ask?.resultFor({ behavior: "deny", message: "Not now." })).toEqual({ result: { decision: { denied: { rejection: "Not now." } } } });
      expect(ask?.resultFor({ behavior: "deny" })).toEqual({ result: { decision: { denied: { rejection: "The person declined." } } } });
    }
  });

  it("asks about a file change and about wider permissions with what Codex wants", () => {
    const file = parseCodexLine(
      JSON.stringify({ id: 5, method: "item/fileChange/requestApproval", params: { fileChanges: { "a.txt": { add: "x" } }, reason: "write it", grantRoot: "/work" } }),
    ).ask;
    expect(file).toMatchObject({ tool: "file change", input: { fileChanges: { "a.txt": { add: "x" } }, reason: "write it", grantRoot: "/work" } });
    expect(file?.resultFor({ behavior: "allow" })).toEqual({ result: { decision: "accept" } });
    expect(file?.resultFor({ behavior: "deny" })).toEqual({ result: { decision: "decline" } });

    const permissions = parseCodexLine(JSON.stringify({ id: 6, method: "item/permissions/requestApproval", params: { permissions: { network: true }, reason: "fetch" } })).ask;
    expect(permissions?.input).toEqual({ permissions: { network: true }, reason: "fetch" });
    expect(permissions?.resultFor({ behavior: "allow" })).toEqual({ result: { permissions: { network: true }, scope: "turn" } });
    expect(permissions?.resultFor({ behavior: "deny" })).toEqual({ result: { permissions: {} } });
  });

  it("follows a thread and its turns", () => {
    expect(parseCodexLine(JSON.stringify({ method: "thread/started", params: { thread: { id: "thread-1" } } })).hostSessionId).toBe("thread-1");
    expect(parseCodexLine(JSON.stringify({ method: "turn/started", params: {} })).events).toEqual([{ kind: "state", state: "working" }]);
    expect(parseCodexLine(JSON.stringify({ method: "turn/completed", params: { turn: { status: "completed" } } })).events).toEqual([
      { kind: "turn-end", isError: false, text: "" },
      { kind: "state", state: "idle" },
    ]);
    expect(parseCodexLine(JSON.stringify({ method: "turn/completed", params: { turn: { status: { type: "failed" }, error: { message: "Out of credit." } } } })).events[0]).toEqual({
      kind: "turn-end",
      isError: true,
      text: "Out of credit.",
    });
    expect(parseCodexLine(JSON.stringify({ method: "item/agentMessage/delta", params: { delta: "Hel" } })).events).toEqual([{ kind: "text-delta", text: "Hel" }]);
    expect(parseCodexLine(JSON.stringify({ method: "item/agentMessage/delta", params: { delta: "" } })).events).toEqual([]);
  });

  it("shows each tool as it starts and what it gave back", () => {
    const started = (item: object) => parseCodexLine(JSON.stringify({ method: "item/started", params: { item } })).events;
    const completed = (item: object) => parseCodexLine(JSON.stringify({ method: "item/completed", params: { item } })).events;
    expect(started({ id: "c1", type: "commandExecution", command: "ls" })).toEqual([{ kind: "tool-call", id: "c1", name: "command", input: { command: "ls" } }]);
    expect(started({ id: "f1", type: "fileChange", changes: ["a.txt"] })).toEqual([{ kind: "tool-call", id: "f1", name: "file change", input: { changes: ["a.txt"] } }]);
    expect(started({ id: "m1", type: "mcpToolCall", server: "github", tool: "search", arguments: { q: "x" } })).toEqual([
      { kind: "tool-call", id: "m1", name: "github/search", input: { q: "x" } },
    ]);
    expect(started({ id: "d1", type: "dynamicToolCall", arguments: {} })).toEqual([{ kind: "tool-call", id: "d1", name: "tool", input: {} }]);
    expect(started({ id: "r1", type: "reasoning" })).toEqual([]);
    expect(started({ type: "commandExecution" })).toEqual([]);

    expect(completed({ id: "a1", type: "agentMessage", text: "Done." })).toEqual([{ kind: "message", role: "assistant", text: "Done." }]);
    expect(completed({ id: "c1", type: "commandExecution", status: "failed", aggregatedOutput: "no such file" })).toEqual([
      { kind: "tool-result", id: "c1", isError: true, text: "no such file" },
    ]);
    expect(completed({ id: "m1", type: "mcpToolCall", status: { type: "completed" }, error: { message: "rate limited" } })).toEqual([
      { kind: "tool-result", id: "m1", isError: false, text: "rate limited" },
    ]);
    expect(completed({ id: "d1", type: "dynamicToolCall", status: "declined", result: { rows: 2 } })).toEqual([{ kind: "tool-result", id: "d1", isError: true, text: '{"rows":2}' }]);
    const long = completed({ id: "c2", type: "commandExecution", status: "completed", aggregatedOutput: "x".repeat(2_500) })[0];
    expect(long?.kind === "tool-result" ? long.text.length : 0).toBe(2_003);
    expect(completed({ id: "r1", type: "reasoning" })).toEqual([]);
  });

  it("reports the session's own tools failing to start, and Codex's errors", () => {
    expect(parseCodexLine(JSON.stringify({ method: "mcpServer/startupStatus/updated", params: { name: "nightshift", status: "failed", error: "port closed" } })).events).toEqual([
      { kind: "error", message: "port closed" },
    ]);
    expect(parseCodexLine(JSON.stringify({ method: "mcpServer/startupStatus/updated", params: { name: "nightshift", status: "failed" } })).events).toEqual([
      { kind: "error", message: "the session's tools could not start" },
    ]);
    expect(parseCodexLine(JSON.stringify({ method: "mcpServer/startupStatus/updated", params: { name: "github", status: "failed" } })).events).toEqual([]);
    expect(parseCodexLine(JSON.stringify({ method: "error", params: { error: { message: "stream closed" } } })).events).toEqual([{ kind: "error", message: "stream closed" }]);
    expect(parseCodexLine(JSON.stringify({ method: "error", params: {} })).events).toEqual([{ kind: "error", message: "Codex reported an error" }]);
    expect(parseCodexLine(JSON.stringify({ method: "account/updated", params: {} })).events).toEqual([]);
  });

  it("reads the answer to the app's own request, and skips lines with nothing to show", () => {
    expect(parseCodexLine(JSON.stringify({ id: 2, result: { thread: { id: "thread-2" } } })).response).toEqual({ id: 2, ok: true, threadId: "thread-2" });
    expect(parseCodexLine(JSON.stringify({ id: 3, result: {} })).response).toEqual({ id: 3, ok: true });
    expect(parseCodexLine(JSON.stringify({ id: 4, error: { message: "no such thread" } })).response).toEqual({ id: 4, ok: false, error: "no such thread" });
    expect(parseCodexLine(JSON.stringify({ id: 5, error: "nope" })).response).toEqual({ id: 5, ok: false, error: "Codex rejected the request" });
    expect(parseCodexLine("   ")).toEqual({ events: [] });
    expect(parseCodexLine("[1, 2]")).toEqual({ events: [] });
    expect(parseCodexLine(JSON.stringify({ id: 6 }))).toEqual({ events: [] });
  });
});
