import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../../contracts/api.js";
import type { SettingsResponse } from "../../contracts/settings.js";
import { SETTINGS_PATHS } from "../../contracts/settings.js";
import { loadConfig } from "../infrastructure/config.js";
import { type RunningApp, startApp } from "./start.js";

describe("settings over HTTP", () => {
  let root: string;
  let app: RunningApp;
  const call = (path: string, init: RequestInit = {}) =>
    fetch(`${app.url}${path}`, { ...init, headers: { [AUTH.headerName]: app.key, ...Object.fromEntries(new Headers(init.headers)) } });

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-settings-"));
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config") };
    app = await startApp(loadConfig({ port: 0, openBrowser: false }, env, "linux"), { logger: false, env });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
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
    const stored: unknown = JSON.parse(await readFile(join(root, "config", "nightshift", "app", "settings.json"), "utf8"));
    expect(stored).toMatchObject({ theme: "dark", dock: { side: "right", visibility: "shown" } });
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
