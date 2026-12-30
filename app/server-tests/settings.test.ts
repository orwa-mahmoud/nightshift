import { existsSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { PersonSetting, SettingsResponse } from "../contracts/settings.js";
import { SETTINGS_PATHS } from "../contracts/settings.js";
import { nsChildEnv, nsExit, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const FROM_THE_APP = { "sec-fetch-site": "same-origin" } as const;
const BY_PERSON = { [PERSON_CLICK_HEADER]: "1", ...FROM_THE_APP } as const;

describe("settings over HTTP", () => {
  let root: string;
  let app: RunningServer;
  let env: Record<string, string>;
  const call = (path: string, init: RequestInit = {}) =>
    fetch(`${app.url}${path}`, { ...init, headers: { [AUTH.headerName]: app.key, ...Object.fromEntries(new Headers(init.headers)) } });

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-settings-");
    env = { HOME: root, XDG_CONFIG_HOME: join(root, "config") };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("starts from the defaults and remembers a change in the person's app folder", async () => {
    const first = (await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse;
    expect(first.settings.theme).toBe("system");
    const saved = await call(SETTINGS_PATHS.settings, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ theme: "dark", dock: { side: "right" } }),
    });
    expect(saved.status).toBe(200);
    // The change is kept in the app's own store, so a server started again still has it.
    await app.close();
    app = await startServer(env);
    const again = (await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse;
    expect(again.settings).toMatchObject({ theme: "dark", dock: { side: "right", visibility: "shown" } });
    expect(existsSync(join(root, "config", "nightshift", "app", "app.db"))).toBe(true);
  });

  it("keeps the order of the models, the hidden ones and the ones turned off, by connection, across a restart", async () => {
    const put = (models: unknown) => call(SETTINGS_PATHS.settings, { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify({ models }) });
    const first = (await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse;
    expect(first.settings.models).toEqual({ connections: {}, roles: {}, projects: {} });
    expect(first.settings.contextThresholds).toEqual({ amber: 60, red: 80 });
    expect((await put({ connections: { "claude/sign-in": { order: ["opus", "sonnet"], hidden: ["haiku"] } }, roles: { reviewer: { "claude/sign-in": ["sonnet", "opus"] } } })).status).toBe(200);
    // A later change names only what it changes; the same model on another connection is its own choice.
    expect((await put({ connections: { "claude/sign-in": { disabled: ["opus"] }, "claude/work": { hidden: ["opus"] } } })).status).toBe(200);
    await app.close();
    app = await startServer(env);
    const kept = (await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse;
    expect(kept.settings.models).toEqual({
      connections: {
        "claude/sign-in": { order: ["opus", "sonnet"], hidden: ["haiku"], disabled: ["opus"] },
        "claude/work": { order: [], hidden: ["opus"], disabled: [] },
      },
      roles: { reviewer: { "claude/sign-in": ["sonnet", "opus"] } },
      projects: {},
    });
    const refused = await put({ connections: { "not a connection": { order: [] } } });
    expect(refused.status).toBe(400);
    expect(((await refused.json()) as { error: string }).error).toBe(ERROR_CODES.invalidSettings);
  });

  it("keeps that the tour was seen, and opens it again when asked", async () => {
    const put = (tourSeen: unknown) => call(SETTINGS_PATHS.settings, { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify({ tourSeen }) });
    expect(((await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse).settings.tourSeen).toBe(false);
    expect((await put(true)).status).toBe(200);
    await app.close();
    app = await startServer(env);
    expect(((await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse).settings.tourSeen).toBe(true);
    expect(((await (await put(false)).json()) as SettingsResponse).settings.tourSeen).toBe(false);
    expect((await put("yes")).status).toBe(400);
  });

  it("brings in the settings an earlier version kept as a file, and keeps that file beside the store", async () => {
    await app.close();
    const folder = join(root, "config", "nightshift", "app");
    await removeFolder(folder);
    await mkdir(folder, { recursive: true });
    await writeFile(join(folder, "settings.json"), `${JSON.stringify({ theme: "light" })}\n`);
    app = await startServer(env);
    const read = (await (await call(SETTINGS_PATHS.settings)).json()) as SettingsResponse;
    expect(read.settings.theme).toBe("light");
    expect(existsSync(join(folder, "settings.json"))).toBe(false);
    expect(JSON.parse(await readFile(join(folder, "before-app-db", "settings.json"), "utf8"))).toEqual({ theme: "light" });
  });

  it("keeps the person's names where ns person keeps them, and refuses one a record cannot hold", async () => {
    const put = (names: unknown) => call(SETTINGS_PATHS.person, { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(names) });
    const read = async () => (await (await call(SETTINGS_PATHS.person)).json()) as PersonSetting;
    expect(await read()).toMatchObject({ name: "", computer: "" });
    const saved = await put({ name: "Ada", computer: "laptop" });
    expect(saved.status).toBe(200);
    expect(await saved.json()).toMatchObject({ name: "Ada", computer: "laptop" });
    const told = await nsExit(["person"], { cwd: root, env: { ...nsChildEnv(), ...env } });
    expect(told.stdout, told.stderr).toContain("name Ada\ncomputer laptop\n");
    for (const names of [{ name: "Ada · desk" }, { name: 7 }, null]) {
      const refused = await put(names);
      expect(refused.status).toBe(400);
      expect(((await refused.json()) as { error: string }).error).toBe(ERROR_CODES.invalidSettings);
    }
    // A name left out stays, and an empty one is taken off.
    await put({ computer: "" });
    expect(await read()).toMatchObject({ name: "Ada", computer: "" });
  });

  it("turns Sign what I do on with the person's click, makes one key, and keeps it when signing is turned off", async () => {
    await app.close();
    const gitconfig = join(root, "gitconfig");
    await writeFile(gitconfig, "");
    env = { ...env, NIGHTSHIFT_KEYCHAIN: "memory", GIT_CONFIG_GLOBAL: gitconfig, GIT_CONFIG_NOSYSTEM: "1" };
    app = await startServer(env);
    const put = (body: unknown, headers: Record<string, string> = {}) =>
      call(SETTINGS_PATHS.person, { method: "PUT", headers: { "content-type": "application/json", ...headers }, body: JSON.stringify(body) });
    const read = async () => (await (await call(SETTINGS_PATHS.person)).json()) as PersonSetting;
    const folder = join(root, "config", "nightshift");
    expect(await read()).toMatchObject({ signing: { on: false, decisions: false, plans: false, starts: false, reviews: false, fingerprint: null } });

    const unsigned = await put({ signing: { on: true } });
    expect(unsigned.status).toBe(HTTP_STATUS.forbidden);
    expect(((await unsigned.json()) as { error: string }).error).toBe(ERROR_CODES.forbiddenOrigin);
    expect((await read()).signing.on).toBe(false);
    expect(existsSync(join(folder, "signing"))).toBe(false);

    const nameless = await put({ signing: { on: true } }, BY_PERSON);
    expect(nameless.status).toBe(400);
    expect(((await nameless.json()) as { error: string }).error).toBe(ERROR_CODES.invalidSettings);
    expect((await read()).signing).toMatchObject({ on: false, fingerprint: null });
    expect(existsSync(join(folder, "signing"))).toBe(false);

    expect((await put({ name: "Ada" })).status).toBe(200);
    const turned = await put({ signing: { on: true } }, BY_PERSON);
    expect(turned.status).toBe(200);
    const made = (await turned.json()) as PersonSetting;
    expect(made.signing).toMatchObject({ on: true, decisions: true, plans: true, starts: true, reviews: true, keyMade: true });
    expect(made.signing.fingerprint).toMatch(/^SHA256:/);
    expect(JSON.stringify(made)).not.toContain("PRIVATE KEY");
    const fingerprint = made.signing.fingerprint;

    const again = (await (await put({ signing: { on: true } }, BY_PERSON)).json()) as PersonSetting;
    expect(again.signing.fingerprint).toBe(fingerprint);
    expect(again.signing.keyMade).toBeUndefined();

    const off = (await (await put({ signing: { on: false } }, BY_PERSON)).json()) as PersonSetting;
    expect(off.signing).toMatchObject({ on: false, fingerprint });
    expect(existsSync(join(folder, "signing", "keys.json"))).toBe(true);

    const told = await nsExit(["person", "--sign", "on"], { cwd: root, env: { ...nsChildEnv(), ...env } });
    expect(told.code).not.toBe(0);
    expect(`${told.stdout}${told.stderr}`).toContain("Settings");

    await writeFile(join(folder, "person.json"), `${JSON.stringify({ name: "Ada", shareOffer: "offered" })}\n`);
    expect((await put({ signing: { on: true } }, BY_PERSON)).status).toBe(200);
    expect(JSON.parse(await readFile(join(folder, "person.json"), "utf8"))).toMatchObject({ signWhatIDo: true, shareOffer: "accepted" });
  });

  it("refuses an invalid change with a code", async () => {
    const response = await call(SETTINGS_PATHS.settings, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ theme: "purple" }),
    });
    expect(response.status).toBe(400);
    expect(await response.json()).toEqual({ error: ERROR_CODES.invalidSettings });
  });

  it("keeps the person's own background, serves it, and removes it", async () => {
    const image = Buffer.from("RIFF0000WEBPVP8 fake-bytes");
    const put = await call(SETTINGS_PATHS.background, { method: "PUT", headers: { "content-type": "image/webp" }, body: image });
    expect(put.status).toBe(200);
    expect(((await put.json()) as SettingsResponse).settings.background).toBe("own");
    const served = await call(SETTINGS_PATHS.background);
    expect(served.headers.get("content-type")).toBe("image/webp");
    expect(Buffer.from(await served.arrayBuffer()).equals(image)).toBe(true);
    const removed = (await (await call(SETTINGS_PATHS.background, { method: "DELETE" })).json()) as SettingsResponse;
    expect(removed).toMatchObject({ hasOwnBackground: false, settings: { background: "shipped" } });
  });

  it("refuses a file that is not an image", async () => {
    const response = await call(SETTINGS_PATHS.background, { method: "PUT", headers: { "content-type": "text/plain" }, body: "hello" });
    expect(response.status).toBe(415);
    expect(await response.json()).toEqual({ error: ERROR_CODES.unsupportedImage });
  });
});
