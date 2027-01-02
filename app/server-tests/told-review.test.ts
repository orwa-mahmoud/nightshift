import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ErrorBody } from "../contracts/api.js";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { ReviewResponse, ReviewStarted } from "../contracts/told.js";
import { REVIEW_EDIT_STATES, REVIEW_STATES, TOLD_PATHS } from "../contracts/told.js";
import { fakeAgentPath, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const RULES = "# Lamp\n\nIndent with tabs.\nIndent with two spaces.\nEvery commit says why.\n";
const FOUND = {
  findings: [
    { about: "contradiction", says: "Tabs and spaces are both asked for.", places: [{ text: 1, from: 3, to: 4 }], edits: [{ text: 1, from: 4, to: 4, new: "" }] },
    { about: "overlap", says: "Said again.", places: [{ text: 1, from: 5, to: 5 }], edits: [{ text: 1, from: 5, to: 5, new: "Commits say why." }] },
  ],
};
const MEMORY = "Built with make.\n";
const REPLY = [
  { type: "system", subtype: "init", session_id: "host-1" },
  { type: "assistant", message: { content: [{ type: "text", text: `\`\`\`json\n${JSON.stringify(FOUND)}\n\`\`\`` }] } },
  { type: "result", subtype: "success", is_error: false, result: "" },
];

describe("a second model's review of what an agent is told", () => {
  let root: string;
  let project: string;
  let rules: string;
  let app: RunningServer;

  const post = (path: string, body: unknown) => fetch(`${app.url}${path}`, { method: "POST", headers: { [AUTH.headerName]: app.key, "content-type": "application/json" }, body: JSON.stringify(body) });
  const review = async (id: string) => (await (await fetch(`${app.url}${TOLD_PATHS.review(id)}`, { headers: { [AUTH.headerName]: app.key } })).json()) as ReviewResponse;
  const done = async (id: string): Promise<ReviewResponse> => {
    for (let tries = 0; tries < 400; tries += 1) {
      const now = await review(id);
      if (now.state !== REVIEW_STATES.reading) return now;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error("the review never ended");
  };

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-review-");
    project = join(root, "lamp");
    rules = join(project, "CLAUDE.md");
    await mkdir(project, { recursive: true });
    await writeFile(rules, RULES);
    // Claude keeps a project's memories beside its conversations, whose records name the folder.
    const kept = join(root, ".claude", "projects", "-lamp");
    await mkdir(join(kept, "memory"), { recursive: true });
    await writeFile(join(kept, "s1.jsonl"), `${JSON.stringify({ type: "user", cwd: project })}\n`);
    await writeFile(join(kept, "memory", "build.md"), MEMORY);
    const script = join(root, "script.json");
    await writeFile(script, JSON.stringify([REPLY]));
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("starts a reader that is given none of the files as its own, and changes a file only at the person's yes", async () => {
    const { id } = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "plan", projectId: projectIdOf(project) })).json()) as ChatSessionSummary;
    const { sessionId } = (await (await post(TOLD_PATHS.reviews, { sessionId: id, everyAgent: false, host: "claude", title: "Texts", language: "en" })).json()) as ReviewStarted;
    const found = await done(sessionId);
    const args = JSON.parse(await readFile(join(root, "args.json"), "utf8")) as string[];
    expect(args).toContain("--safe-mode");
    expect(args[args.indexOf("--tools") + 1], "every tool is closed").toBe("");
    expect(found.findings.map(({ about, places }) => [about, places[0]?.path, places[0]?.words])).toEqual([
      ["contradiction", rules, "Indent with tabs.\nIndent with two spaces."],
      ["overlap", rules, "Every commit says why."],
    ]);
    expect(found.texts, "the rules and the project's memory").toBe(2);
    expect(await readFile(rules, "utf8")).toBe(RULES);

    const [first, second] = found.findings.map(({ edits }) => edits[0]);
    const after = (await (await post(TOLD_PATHS.accept(sessionId), { key: first?.key })).json()) as ReviewResponse;
    expect(after.findings.map(({ edits }) => edits[0]?.state)).toEqual([REVIEW_EDIT_STATES.accepted, REVIEW_EDIT_STATES.open]);
    // The line the second edit replaces has moved up, and is still found.
    await post(TOLD_PATHS.accept(sessionId), { key: second?.key });
    expect(await readFile(rules, "utf8")).toBe("# Lamp\n\nIndent with tabs.\nCommits say why.\n");
  });

  it("refuses an edit whose lines the person has changed since", async () => {
    const { id } = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "plan", projectId: projectIdOf(project) })).json()) as ChatSessionSummary;
    const { sessionId } = (await (await post(TOLD_PATHS.reviews, { sessionId: id, everyAgent: false, host: "claude", title: "Texts", language: "en" })).json()) as ReviewStarted;
    const found = await done(sessionId);
    await writeFile(rules, "Indent as the file does.\n");
    expect((await review(sessionId)).findings[0]?.edits[0]?.state).toBe(REVIEW_EDIT_STATES.moved);
    const refused = await post(TOLD_PATHS.accept(sessionId), { key: found.findings[0]?.edits[0]?.key });
    expect([refused.status, ((await refused.json()) as ErrorBody).error]).toEqual([409, ERROR_CODES.fileChanged]);
    expect(await readFile(rules, "utf8")).toBe("Indent as the file does.\n");
  });
});
