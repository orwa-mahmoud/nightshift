import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ErrorBody } from "../contracts/api.js";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { FoundSkillsResponse, SkillImportResponse, SkillsResponse } from "../contracts/skills.js";
import { FOUND_SKILLS_FOLDER_PARAM, SHIPPED_SKILL_SOURCE, SHIPPED_SKILLS, SKILL_PATHS } from "../contracts/skills.js";
import { call, fakeAgentPath, pluginRoot, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const BRAINSTORM = { source: SHIPPED_SKILL_SOURCE, key: SHIPPED_SKILLS.brainstorm };
const skillText = (name: string, words: string) => `---\nname: ${name}\ndescription: ${words}\n---\n\nAsk first.\n`;

describe("planning in the app", () => {
  let root: string;
  let app: RunningServer;
  let argsFile: string;

  const json = async <T>(answer: Promise<Response>): Promise<T> => (await (await answer).json()) as T;
  const change = (id: string, body: unknown, click = false) =>
    fetch(`${app.url}${CHAT_PATHS.session(id)}`, { method: "PATCH", headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...(click ? { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" } : {}) }, body: JSON.stringify(body) });
  const start = (over: object = {}) => call(app, CHAT_PATHS.sessions, { host: "claude", purpose: "assistant", ...over });

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-planning-");
    argsFile = join(root, "agent-args.json");
    const skill = join(root, ".claude", "skills", "ideas");
    await mkdir(skill, { recursive: true });
    await writeFile(join(skill, "SKILL.md"), skillText("ideas", "Work out ideas."));
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: join(root, "config"), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, ...(await fakeAgentPath(join(root, "bin"), "claude", argsFile)) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("starts a conversation in the agent's plan mode, and lets only the person's click end it", async () => {
    const session = await json<ChatSessionSummary>(start({ planMode: true, skills: [BRAINSTORM] }));
    expect(session).toMatchObject({ planMode: true, skills: [BRAINSTORM] });
    expect((await call(app, CHAT_PATHS.messages(session.id), { text: "a sync button" })).status).toBe(202);
    await expect.poll(() => readFile(argsFile, "utf8").catch(() => "")).toContain('"--permission-mode","plan"');
    expect((await change(session.id, { planMode: false })).status).toBe(403);
    expect(await json<ChatSessionSummary>(change(session.id, { planMode: false }, true))).toMatchObject({ planMode: false, skills: [BRAINSTORM] });
  });

  it("keeps the skills chosen for a conversation and refuses one there is none of", async () => {
    const { id } = await json<ChatSessionSummary>(start());
    expect(await json<ChatSessionSummary>(change(id, { skills: [BRAINSTORM] }))).toMatchObject({ skills: [BRAINSTORM] });
    for (const wrong of [{ skills: [{ source: "personal", key: "nowhere" }] }, { skills: "brainstorm" }, { skills: [{ key: "x" }] }, { skills: [], model: "opus" }]) {
      expect((await change(id, wrong)).status, JSON.stringify(wrong)).toBe(400);
    }
    expect((await start({ skills: [{ source: "personal", key: "nowhere" }] })).status).toBe(400);
  });

  it("finds a skill an agent keeps and imports it once under each name", async () => {
    const { found } = await json<FoundSkillsResponse>(call(app, SKILL_PATHS.found));
    expect(found).toMatchObject([{ key: "ideas", host: "claude", taken: false }]);
    const folder = found[0]?.folder ?? "";
    const made = await call(app, SKILL_PATHS.import, { folder });
    expect(made.status).toBe(201);
    expect(await json<SkillImportResponse>(Promise.resolve(made))).toMatchObject({ skill: { source: "personal", key: "ideas", instructions: "Ask first." }, leftOut: [] });
    const again = await call(app, SKILL_PATHS.import, { folder });
    expect([again.status, (await json<ErrorBody>(Promise.resolve(again))).error]).toEqual([409, ERROR_CODES.skillNameNeeded]);
    expect((await call(app, SKILL_PATHS.import, { folder, as: "ideas-2" })).status).toBe(201);
    const none = await call(app, SKILL_PATHS.import, { text: "just words" });
    expect([none.status, (await json<ErrorBody>(Promise.resolve(none))).error]).toEqual([400, ERROR_CODES.notASkill]);
    const inFolder = await json<FoundSkillsResponse>(call(app, `${SKILL_PATHS.found}?${FOUND_SKILLS_FOLDER_PARAM}=${encodeURIComponent(folder)}`));
    expect(inFolder.found).toMatchObject([{ key: "ideas", host: null, taken: true }]);
    const { skills } = await json<SkillsResponse>(call(app, SKILL_PATHS.skills));
    expect(skills.map(({ source, key }) => `${source}/${key}`)).toEqual(["personal/ideas", "personal/ideas-2", "nightshift/brainstorm"]);
  });
});
