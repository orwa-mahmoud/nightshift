import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { ChatSessionSummary, RewindResponse, SessionDetail } from "../contracts/chat.js";
import { CHAT_PATHS, REWIND_WAYS } from "../contracts/chat.js";
import { fakeAgentPath, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const answer = (text: string) => [{ type: "system", subtype: "init", session_id: "host-1" }, { type: "assistant", message: { content: [{ type: "text", text }] } }, { type: "result", subtype: "success", is_error: false, result: "" }];

/** What the stand-in agent answers, one for each message it is sent, whichever conversation sends it. */
const ANSWERS = ["First answer.", "Second answer.", "Third answer.", "Fourth answer.", "A better second answer."];

describe("rewinding a conversation over HTTP", () => {
  let root: string;
  let app: RunningServer;
  let argsFile: string;
  let script: string;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const post = (path: string, body: unknown) => fetch(`${app.url}${path}`, { method: "POST", headers: headers(), body: JSON.stringify(body) });
  const detailOf = async (id: string) => (await (await fetch(`${app.url}${CHAT_PATHS.session(id)}`, { headers: headers() })).json()) as SessionDetail;
  /** The session once its turn `turn` has ended. */
  const settled = async (id: string, turn: number): Promise<SessionDetail> => {
    const deadline = Date.now() + 8_000;
    while (Date.now() < deadline) {
      const detail = await detailOf(id);
      if (detail.events.some((kept) => kept.turn === turn && kept.event.kind === "turn-end") && detail.session.state !== "working") return detail;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error(`turn ${String(turn)} of ${id} never ended`);
  };
  const said = (detail: SessionDetail): string[] => detail.events.flatMap((kept) => (kept.event.kind === "message" ? [kept.event.text] : []));

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-rewind-");
    script = join(root, "script.json");
    argsFile = join(root, "args.json");
    await writeFile(script, JSON.stringify(ANSWERS.map(answer)));
    await mkdir(join(root, "config", "nightshift"), { recursive: true });
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config"), NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", argsFile)) };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("starts a new conversation from the second of four messages and leaves the old one as it was", async () => {
    const session = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    const questions = ["First question.", "Second question.", "Third question.", "Fourth question."];
    for (const [index, text] of questions.entries()) {
      expect((await post(CHAT_PATHS.messages(session.id), { text })).status).toBe(202);
      await settled(session.id, index + 1);
    }
    const before = await detailOf(session.id);
    const second = before.events.find((kept) => kept.event.kind === "message" && kept.event.text === "Second question.");
    if (second === undefined) throw new Error("the second message was not kept");

    // Only one of the person's own messages, with something to say, can be rewound to.
    const reply = before.events.find((kept) => kept.event.kind === "message" && kept.event.role === "assistant");
    expect((await post(CHAT_PATHS.rewind(session.id), { seq: reply?.seq, text: "again" })).status).toBe(400);
    expect((await post(CHAT_PATHS.rewind(session.id), { seq: second.seq })).status).toBe(400);
    expect((await post(CHAT_PATHS.rewind("nobody"), { seq: second.seq, text: "again" })).status).toBe(404);

    const rewound = await post(CHAT_PATHS.rewind(session.id), { seq: second.seq, text: "Second question, asked better." });
    expect(rewound.status).toBe(200);
    const carried = (await rewound.json()) as RewindResponse;
    // Claude Code has no way to fork at an earlier message, so the new agent is told the history.
    expect(carried.how).toBe(REWIND_WAYS.history);
    expect(carried.session.id).not.toBe(session.id);

    // The new conversation holds what came before the message, then the new words and their answer.
    const next = await settled(carried.session.id, 2);
    expect(said(next)).toEqual(["First question.", "First answer.", "Second question, asked better.", "A better second answer."]);
    expect(next.events.find((kept) => kept.event.kind === "rewind")?.event).toEqual({ kind: "rewind", from: session.id, how: REWIND_WAYS.history });
    const numbers = next.events.map((kept) => kept.seq);
    expect(numbers).toEqual([...numbers].sort((a, b) => a - b));
    expect(new Set(numbers).size).toBe(numbers.length);

    // Its agent started fresh, was told only what was said before the message, and was handed the new words once.
    const args = JSON.parse(await readFile(argsFile, "utf8")) as string[];
    expect(args).not.toContain("--resume");
    const told = await readFile(args[args.indexOf("--append-system-prompt-file") + 1] ?? "", "utf8");
    expect(told).toContain("First answer.");
    for (const later of ["Second question.", "Second answer.", "Third", "Fourth"]) expect(told, later).not.toContain(later);
    const handed = (await readFile(`${script}.received`, "utf8")).trim().split("\n");
    expect(handed).toHaveLength(5);
    expect(handed[4]).toContain("Second question, asked better.");

    // The old conversation is in the list, with everything it had.
    const after = await detailOf(session.id);
    expect(after.events).toEqual(before.events);
    const listed = (await (await fetch(`${app.url}${CHAT_PATHS.sessions}`, { headers: headers() })).json()) as { sessions: ChatSessionSummary[] };
    expect(listed.sessions.map((each) => each.id).sort()).toEqual([session.id, carried.session.id].sort());
  });
});
