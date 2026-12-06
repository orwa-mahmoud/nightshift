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
    expect(parseCodexLine("not json").events).toEqual([{ kind: "error", message: expect.stringContaining("not JSON") }]);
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
});
