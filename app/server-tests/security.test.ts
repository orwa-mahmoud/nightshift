import { mkdir, readFile, writeFile } from "node:fs/promises";
import { request } from "node:http";
import { connect } from "node:net";
import { networkInterfaces } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { SignedIn } from "../contracts/api.js";
import { API_PATHS, AUTH, ERROR_CODES } from "../contracts/api.js";
import { CATALOG_MCP_PATH } from "../contracts/catalog.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import { SETTINGS_PATHS } from "../contracts/settings.js";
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

  /** Signs a browser in with the code of the link the start printed, or with another. */
  const signIn = (code = new URL(app.openUrl).searchParams.get(AUTH.codeParam) ?? "") =>
    raw(app, { method: "POST", path: API_PATHS.signIn, headers: { "content-type": "application/json", origin: `http://127.0.0.1:${String(app.port)}`, "sec-fetch-site": "same-origin" }, body: JSON.stringify({ code }) });

  it("refuses a request without the key, with a wrong one, and with the key in the address or a cookie", async () => {
    const none = await raw(app, { path: API_PATHS.projects });
    expect(none.status).toBe(401);
    expect(json(none)).toEqual({ error: ERROR_CODES.unauthorized });
    for (const headers of [{ [AUTH.headerName]: "wrong" }, { [AUTH.sessionHeader]: "wrong" }, { [AUTH.sessionHeader]: app.key }, { cookie: `nightshift_key=${app.key}` }])
      expect((await raw(app, { path: API_PATHS.projects, headers })).status).toBe(401);
    expect((await raw(app, { path: `${API_PATHS.projects}?${AUTH.passParam}=${app.key}` })).status).toBe(401);
    expect((await raw(app, { path: API_PATHS.projects, headers: { [AUTH.headerName]: app.key } })).status).toBe(200);
  });

  it("signs one browser in with its link, once, and never shows it the key or sets it a cookie", async () => {
    expect(app.openUrl).not.toContain(app.key);
    const reply = await signIn();
    expect(reply.status).toBe(200);
    expect(reply.body).not.toContain(app.key);
    expect(reply.headers["set-cookie"]).toBeUndefined();
    const { session, pass } = json(reply) as SignedIn;
    expect((await raw(app, { path: API_PATHS.projects, headers: { [AUTH.sessionHeader]: session } })).status).toBe(200);
    expect((await signIn()).status).toBe(401);
    expect((await signIn("made.up")).status).toBe(401);

    // Whatever a browser sends by itself to a port of this computer opens nothing here.
    expect((await raw(app, { path: API_PATHS.projects, headers: { cookie: `${AUTH.sessionHeader}=${session}` } })).status).toBe(401);

    // The pass is for what a browser loads without headers, and for reading it only.
    const loaded = `${SETTINGS_PATHS.background}?${AUTH.passParam}=${pass}`;
    const background = await raw(app, { path: loaded });
    expect(background.status).toBe(404);
    expect(background.headers["content-security-policy"]).toContain("sandbox");
    expect((await raw(app, { method: "DELETE", path: loaded })).status).toBe(401);
    expect((await raw(app, { path: `${API_PATHS.projects}?${AUTH.passParam}=${pass}` })).status).toBe(401);
  });

  it("keeps a browser signed in to one app when it signs in to another, whose session is worth nothing here", async () => {
    const mine = json(await signIn()) as SignedIn;
    const other = await startServer({ HOME: root, XDG_CONFIG_HOME: join(root, "config") });
    try {
      const code = new URL(other.openUrl).searchParams.get(AUTH.codeParam) ?? "";
      expect((await signIn(code)).status).toBe(401);
      const theirs = json(await raw(other, { method: "POST", path: API_PATHS.signIn, headers: { "content-type": "application/json" }, body: JSON.stringify({ code }) })) as SignedIn;
      const status = async (at: RunningServer, session: string) => (await raw(at, { path: API_PATHS.projects, headers: { [AUTH.sessionHeader]: session } })).status;
      expect([await status(app, mine.session), await status(other, theirs.session), await status(app, theirs.session), await status(other, mine.session)]).toEqual([200, 200, 401, 401]);
    } finally {
      await other.close();
    }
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

  it("opens the page in a tab reached from another site, but answers no call from it and stands in no frame", async () => {
    const navigation = { "sec-fetch-site": "cross-site", "sec-fetch-mode": "navigate" };
    const { pathname, search } = new URL(app.openUrl);
    const page = await raw(app, { path: `${pathname}${search}`, headers: { ...navigation, "sec-fetch-dest": "document" } });
    expect(page.status).toBe(200);
    expect(page.headers["content-security-policy"]).toBe("frame-ancestors 'none'");
    expect((await raw(app, { path: "/", headers: { ...navigation, "sec-fetch-dest": "iframe" } })).status).toBe(403);
    const { session } = json(await signIn()) as SignedIn;
    expect((await raw(app, { path: API_PATHS.projects, headers: { ...navigation, "sec-fetch-dest": "document", [AUTH.sessionHeader]: session } })).status).toBe(403);
    expect((await raw(app, { method: "POST", path: API_PATHS.signIn, headers: { origin: "http://127.0.0.1:9" }, body: "{}" })).status).toBe(403);
    expect((await raw(app, { method: "POST", path: "/", headers: { ...navigation, "sec-fetch-dest": "document" } })).status).toBe(403);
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
