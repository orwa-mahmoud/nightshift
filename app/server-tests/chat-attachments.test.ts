import { existsSync } from "node:fs";
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { AttachmentsRefused, ChatAttachment, ChatSessionSummary, SessionDetail } from "../contracts/chat.js";
import { ATTACHMENT_NAME_PARAM, CHAT_PATHS } from "../contracts/chat.js";
import { SETTINGS_PATHS } from "../contracts/settings.js";
import { fakeAgentPath, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const END = { type: "result", subtype: "success", is_error: false, result: "" };
const reply = (text: string) => [{ type: "system", subtype: "init", session_id: "host-1" }, { type: "assistant", message: { content: [{ type: "text", text }] } }, END];

describe("files, images and records in a message", () => {
  let root: string;
  let project: string;
  let script: string;
  let app: RunningServer;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const post = (path: string, body: unknown, method = "POST") => fetch(`${app.url}${path}`, { method, headers: headers(), body: JSON.stringify(body) });
  const upload = (id: string, name: string, type: string, body: Uint8Array) =>
    fetch(`${app.url}${CHAT_PATHS.attachments(id)}?${ATTACHMENT_NAME_PARAM}=${encodeURIComponent(name)}`, { method: "POST", headers: { [AUTH.headerName]: app.key, "content-type": type }, body });
  const start = async (body: Record<string, string>) => (await (await post(CHAT_PATHS.sessions, { host: "claude", ...body })).json()) as ChatSessionSummary;
  /** What the stand-in agent was handed so far; nothing before its first message. */
  const received = async (): Promise<unknown[]> =>
    existsSync(`${script}.received`)
      ? (await readFile(`${script}.received`, "utf8"))
          .split("\n")
          .filter((line) => line !== "")
          .map((line) => JSON.parse(line) as unknown)
      : [];
  const until = async <T>(read: () => Promise<T | undefined>): Promise<T> => {
    const deadline = Date.now() + 8_000;
    while (Date.now() < deadline) {
      const found = await read();
      if (found !== undefined) return found;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error("what was waited for never came");
  };

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-attach-"));
    script = join(root, "script.json");
    await writeFile(script, JSON.stringify([reply("A picture of a harbor."), reply("Read it.")]));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("takes a pasted image and a file larger than any JSON body, and the agent gets the image as an image and the file by its path", async () => {
    const session = await start({ purpose: "assistant" });
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
    const pasted = await upload(session.id, "Screenshot 1.png", "image/png", png);
    expect(pasted.status).toBe(201);
    const image = (await pasted.json()) as ChatAttachment;
    expect(image).toMatchObject({ kind: "upload", name: "Screenshot 1.png", mediaType: "image/png", bytes: png.length, present: true, delivery: "image", refusal: null });
    const shown = await fetch(`${app.url}${CHAT_PATHS.attachment(session.id, image.id)}`, { headers: headers() });
    expect(shown.headers.get("content-type")).toBe("image/png");
    expect(new Uint8Array(await shown.arrayBuffer())).toEqual(png);

    // Three megabytes, written as it arrives: far past what the server reads of a JSON body.
    const log = new Uint8Array(3 * 1024 * 1024).fill(65);
    const dropped = (await (await upload(session.id, "build.log", "text/plain", log)).json()) as ChatAttachment;
    expect(dropped).toMatchObject({ bytes: log.length, delivery: "path" });
    expect((await readFile(dropped.path)).length).toBe(log.length);

    expect((await post(CHAT_PATHS.messages(session.id), { text: "What is this?", attachments: [image.id, dropped.id] })).status).toBe(202);
    const [heard] = await until(async () => {
      const lines = await received();
      return lines.length > 0 ? lines : undefined;
    });
    const content = (heard as { message: { content: { type: string; text?: string; source?: { media_type: string; data: string } }[] } }).message.content;
    expect(content[1]?.source).toEqual({ type: "base64", media_type: "image/png", data: Buffer.from(png).toString("base64") });
    expect(content[0]?.text).toContain(`build.log (file): ${dropped.path}`);
    const detail = (await (await fetch(`${app.url}${CHAT_PATHS.session(session.id)}`, { headers: headers() })).json()) as SessionDetail;
    const attached = detail.events.find((kept) => kept.event.kind === "attachments");
    expect(attached?.event).toMatchObject({ items: [{ id: image.id, delivery: "image" }, { id: dropped.id, delivery: "path" }] });
  });

  it("attaches the project's receipt by its path with one request, and refuses one outside the records folder", async () => {
    const session = await start({ purpose: "plan", projectId: projectIdOf(project) });
    await mkdir(join(project, ".nightshift", "receipts"), { recursive: true });
    await writeFile(join(project, ".nightshift", "receipts", "1-heading.md"), "# 1. Heading\n");
    const answer = await post(CHAT_PATHS.attachments(session.id), { record: "receipt", path: ".nightshift/receipts/1-heading.md" });
    expect(answer.status).toBe(201);
    const receipt = (await answer.json()) as ChatAttachment;
    expect(receipt).toMatchObject({ kind: "record", record: "receipt", name: "1-heading.md", delivery: "path" });
    expect((await post(CHAT_PATHS.attachments(session.id), { record: "receipt", path: "../package.json" })).status).toBe(404);

    expect((await post(CHAT_PATHS.messages(session.id), { text: "", attachments: [receipt.id] })).status).toBe(202);
    const [heard] = await until(async () => {
      const lines = await received();
      return lines.length > 0 ? lines : undefined;
    });
    expect((heard as { message: { content: string } }).message.content).toContain(`1-heading.md (the project's receipt): ${receipt.path}`);
  });

  it("refuses an upload past the person's limit with the limit named, and keeps nothing of it", async () => {
    const session = await start({ purpose: "assistant" });
    expect((await post(SETTINGS_PATHS.settings, { attachments: { maxBytes: 1000 } }, "PUT")).status).toBe(200);
    const refused = await upload(session.id, "big.bin", "application/octet-stream", new Uint8Array(5000));
    expect(refused.status).toBe(413);
    const body = (await refused.json()) as AttachmentsRefused;
    expect(body.error).toBe(ERROR_CODES.attachmentsRefused);
    expect(body.attachments[0]?.refusal).toEqual({ code: "person-limit", limit: 1000 });
    // The server still answers: a refused upload does not cut the connection or stop the next one.
    const fits = await upload(session.id, "small.bin", "application/octet-stream", new Uint8Array(10));
    expect(fits.status).toBe(201);
  });

  it("sends nothing of a message whose file is gone, names the file, and lets it go once the file is taken off", async () => {
    const session = await start({ purpose: "assistant" });
    const gone = (await (await upload(session.id, "notes.txt", "text/plain", new TextEncoder().encode("notes"))).json()) as ChatAttachment;
    await rm(gone.path);
    const refused = await post(CHAT_PATHS.messages(session.id), { text: "Read this.", attachments: [gone.id] });
    expect(refused.status).toBe(409);
    const body = (await refused.json()) as AttachmentsRefused;
    expect(body.attachments).toMatchObject([{ id: gone.id, present: false, refusal: { code: "missing" } }]);
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(await received()).toEqual([]);
    // Taken off, it goes; the attachment itself is gone from the conversation.
    expect((await fetch(`${app.url}${CHAT_PATHS.attachment(session.id, gone.id)}`, { method: "DELETE", headers: headers() })).status).toBe(204);
    expect((await post(CHAT_PATHS.messages(session.id), { text: "Read this." })).status).toBe(202);
    const lines = await until(async () => {
      const all = await received();
      return all.length > 0 ? all : undefined;
    });
    expect(lines).toHaveLength(1);
  });
});
