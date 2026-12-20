import { mkdir, readFile, writeFile } from "node:fs/promises";
import { request } from "node:http";
import { connect } from "node:net";
import { networkInterfaces } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../contracts/api.js";
import { CATALOG_MCP_PATH } from "../contracts/catalog.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import { call, claudeMcpOf, fakeAgentPath, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

interface Reply {
  readonly status: number;
  readonly headers: Readonly<Record<string, string | string[] | undefined>>;
  readonly body: string;
}

/** A request with exactly the headers given, `Host` included, as a browser or another page would send it. */
const raw = (app: RunningServer, options: { method?: string; path: string; headers?: Record<string, string>; body?: string }): Promise<Reply> =>
  new Promise((resolve, reject) => {
    const req = request(
      { host: "127.0.0.1", port: app.port, method: options.method ?? "GET", path: options.path, headers: { host: `127.0.0.1:${String(app.port)}`, ...options.headers }, setHost: false },
      (res) => {
        let body = "";
        res.setEncoding("utf8");
        res.on("data", (chunk: string) => (body += chunk));
        res.on("end", () => { resolve({ status: res.statusCode ?? 0, headers: res.headers, body }); });
      },
    );
    req.on("error", reject);
    req.end(options.body);
  });

const json = (reply: Reply): unknown => JSON.parse(reply.body);

/** An address of this computer that is not the loopback one, when it has one. */
const outsideAddress = (): string | undefined =>
  Object.values(networkInterfaces())
    .flat()
    .find((address) => address?.family === "IPv4" && !address.internal)?.address;

describe("who may talk to ns ui", () => {
  let root: string;
  let app: RunningServer;
  let argsFile: string;

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-guard-");
    const ui = join(root, "ui");
    await mkdir(ui);
    await writeFile(join(ui, "index.html"), "<!doctype html><title>Nightshift</title>");
    await writeFile(join(root, "secret.txt"), "outside the screens");
    argsFile = join(root, "agent-args.json");
    app = await startServer({
      HOME: root,
      XDG_CONFIG_HOME: join(root, "config"),
      NIGHTSHIFT_APP_UI_ROOT: ui,
      ...(await fakeAgentPath(join(root, "bin"), "claude", argsFile)),
    });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("serves the page afresh each time, and never in place of a file an update took away", async () => {
    const page = await raw(app, { path: "/projects/any" });
    expect([page.status, page.headers["cache-control"]]).toEqual([200, "no-cache"]);
    expect((await raw(app, { path: "/assets/gone-1234.js" })).status).toBe(404);
  });

  it("listens on the loopback address only", async () => {
    const address = outsideAddress();
    expect(address, "the computer needs an address besides the loopback one for this check").toBeDefined();
    const reached = await new Promise<boolean>((resolve) => {
      const socket = connect({ host: address, port: app.port });
      socket.on("connect", () => {
        socket.destroy();
        resolve(true);
      });
      socket.on("error", () => { resolve(false); });
    });
    expect(reached).toBe(false);
  });

  it("refuses a request without the key, with a wrong one, and with the key only in the address", async () => {
    const none = await raw(app, { path: API_PATHS.projects });
    expect(none.status).toBe(401);
    expect(json(none)).toEqual({ error: ERROR_CODES.unauthorized });
    expect((await raw(app, { path: API_PATHS.projects, headers: { [AUTH.headerName]: "wrong" } })).status).toBe(401);
    expect((await raw(app, { path: API_PATHS.projects, headers: { cookie: `${AUTH.cookieName}=wrong` } })).status).toBe(401);
    expect((await raw(app, { path: `${API_PATHS.projects}?${AUTH.queryParam}=${app.key}` })).status).toBe(401);
    expect((await raw(app, { path: API_PATHS.projects, headers: { [AUTH.headerName]: app.key } })).status).toBe(200);
    expect((await raw(app, { path: API_PATHS.projects, headers: { cookie: `${AUTH.cookieName}=${app.key}` } })).status).toBe(200);
  });

  it("refuses another host name and another web page, even with the key", async () => {
    const host = await raw(app, { path: API_PATHS.projects, headers: { host: `attacker.example:${String(app.port)}`, [AUTH.headerName]: app.key } });
    expect(host.status).toBe(403);
    expect(json(host)).toEqual({ error: ERROR_CODES.forbiddenHost });
    const origin = await raw(app, { path: API_PATHS.projects, headers: { origin: "https://evil.example", [AUTH.headerName]: app.key } });
    expect(origin.status).toBe(403);
    expect(json(origin)).toEqual({ error: ERROR_CODES.forbiddenOrigin });
    expect((await raw(app, { path: API_PATHS.projects, headers: { "sec-fetch-site": "cross-site", [AUTH.headerName]: app.key } })).status).toBe(403);
  });

  it("opens the page in a tab reached from another site, but answers no call from it", async () => {
    const navigation = { "sec-fetch-site": "cross-site", "sec-fetch-mode": "navigate" };
    const page = await raw(app, { path: `/?${AUTH.queryParam}=${app.key}`, headers: { ...navigation, "sec-fetch-dest": "document" } });
    expect(page.status).toBe(303);
    expect(String(page.headers["set-cookie"])).toContain(`${AUTH.cookieName}=${app.key}`);
    expect((await raw(app, { path: "/", headers: { ...navigation, "sec-fetch-dest": "iframe" } })).status).toBe(403);
    expect((await raw(app, { path: API_PATHS.projects, headers: { ...navigation, "sec-fetch-dest": "document", cookie: `${AUTH.cookieName}=${app.key}` } })).status).toBe(403);
    expect((await raw(app, { method: "POST", path: "/", headers: { ...navigation, "sec-fetch-dest": "document" } })).status).toBe(403);
  });

  it("moves the key from the link into a cookie, keeps the rest of the address, and sets none for a wrong key", async () => {
    const opened = await raw(app, { path: `/projects?${AUTH.queryParam}=${app.key}&tab=runs` });
    expect(opened.status).toBe(303);
    expect(opened.headers.location).toBe("/projects?tab=runs");
    const cookie = String(opened.headers["set-cookie"]);
    expect(cookie).toContain(`${AUTH.cookieName}=${app.key}`);
    expect(cookie).toContain("HttpOnly");
    expect(cookie).toContain("SameSite=Strict");
    const guessed = await raw(app, { path: `/runs?${AUTH.queryParam}=wrong` });
    expect(guessed.status).toBe(303);
    expect(guessed.headers.location).toBe("/runs");
    expect(guessed.headers["set-cookie"]).toBeUndefined();
  });

  it("serves the screens' page at any address outside the API, and nothing above the screens' folder", async () => {
    const page = await raw(app, { path: "/projects/p1/shifts/r1" });
    expect(page.status).toBe(200);
    expect(page.headers["content-type"]).toContain("text/html");
    expect(page.body).toContain("<title>Nightshift</title>");
    for (const path of ["/../secret.txt", "/%2E%2E/secret.txt", "/..%2Fsecret.txt"]) {
      expect((await raw(app, { path })).body, path).not.toContain("outside the screens");
    }
    const api = await raw(app, { path: "/api/no-such-thing", headers: { [AUTH.headerName]: app.key } });
    expect(api.status).toBe(404);
    expect(json(api)).toEqual({ error: ERROR_CODES.notFound });
    expect((await raw(app, { method: "POST", path: "/projects" })).status).toBe(404);
  });

  it("opens a session's MCP endpoint to that session's token only, never to the app's key or another session's", async () => {
    const start = async (): Promise<ChatSessionSummary> =>
      (await (await call(app, CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    const first = await start();
    await call(app, CHAT_PATHS.messages(first.id), { text: "hello" });
    const { token } = await claudeMcpOf(argsFile);
    expect(await readFile(argsFile, "utf8")).not.toContain(token);
    const second = await start();
    const list = JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list" });
    const ask = (path: string, headers: Record<string, string>) =>
      raw(app, { method: "POST", path, headers: { "content-type": "application/json", accept: "application/json, text/event-stream", ...headers }, body: list });
    expect((await ask(CHAT_PATHS.mcp(first.id), { authorization: `Bearer ${token}` })).status).toBe(200);
    expect((await ask(CHAT_PATHS.mcp(first.id), {})).status).toBe(401);
    expect((await ask(CHAT_PATHS.mcp(first.id), { authorization: "Bearer wrong" })).status).toBe(401);
    expect((await ask(CHAT_PATHS.mcp(first.id), { [AUTH.headerName]: app.key })).status).toBe(401);
    expect((await ask(CHAT_PATHS.mcp(second.id), { authorization: `Bearer ${token}` })).status).toBe(401);
    expect((await ask(CATALOG_MCP_PATH, { authorization: `Bearer ${token}` })).status).toBe(401);
    expect((await ask(CATALOG_MCP_PATH, { [AUTH.headerName]: app.key })).status).toBe(200);
  });
});
