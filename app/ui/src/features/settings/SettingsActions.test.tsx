import { AGENT_PATHS } from "@contracts/agents";
import { APPROVAL_POLICIES } from "@contracts/catalog";
import type { ModelPreferences, ModelPreferencesPatch, SettingsPatch, SettingsResponse } from "@contracts/settings";
import { DEFAULT_APPEARANCE, DEFAULT_ASSISTANT_PLACE, DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE, NO_MODEL_PREFERENCES } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { SettingsActions } from "./SettingsActions";

let current: SettingsResponse;
let saved: SettingsPatch[];
let scheduledOn: unknown[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });

const withModels = (models: ModelPreferences): void => {
  current = { ...current, settings: { ...current.settings, models } };
};

/** The model choices with a change in them, as the server keeps them. */
const kept = (models: ModelPreferences, patch: ModelPreferencesPatch): ModelPreferences => {
  const connections = Object.entries(patch.connections ?? {}).map(([key, change]) => [key, { order: [], hidden: [], disabled: [], ...models.connections[key], ...change }] as const);
  return { ...models, connections: { ...models.connections, ...Object.fromEntries(connections) } };
};

/** The actions once the agents and the settings have answered. */
const start = async () => {
  const catalog = new ActionCatalog(APPROVAL_POLICIES.never);
  renderWithProviders(<SettingsActions />, { catalog });
  await waitFor(() => { expect(catalog.describe("models.order")).toBeDefined(); });
  let calls = 0;
  return (key: string, args: Readonly<Record<string, unknown>>) => {
    calls += 1;
    return catalog.execute({ key, args, idempotencyKey: `call-${String(calls)}` });
  };
};

describe("the settings an agent changes", () => {
  beforeEach(() => {
    current = {
      settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: NO_MODEL_PREFERENCES, assistantPlace: DEFAULT_ASSISTANT_PLACE, ...DEFAULT_APPEARANCE, voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
      hasOwnBackground: false,
    };
    saved = [];
    scheduledOn = [];
    stubFetch(({ url, method, body }) => {
      if (url === AGENT_PATHS.scheduleDefault) {
        const { seat } = body as { readonly seat: string | null };
        scheduledOn.push(seat);
        return json(overviewOf(["codex", "claude"], { scheduleDefault: seat }));
      }
      if (url === AGENT_PATHS.agents) return json(overviewOf(["codex", "claude"]));
      if (url === AGENT_PATHS.agent("claude")) return json(agentOf("claude", [], { installed: false }));
      if (url === AGENT_PATHS.agent("codex")) return json(agentOf("codex", ["gpt-large", "gpt-small", "gpt-tiny"]));
      if (url.includes("/api/settings") && method === "PUT") {
        const patch = body as SettingsPatch;
        saved.push(patch);
        if (patch.models !== undefined) withModels(kept(current.settings.models, patch.models));
        return json(current);
      }
      if (url.includes("/api/settings")) return json(current);
      if (url.includes("/api/projects")) return json({ listPath: "/list", projects: [{ id: "p1", name: "Shop", path: "/work/shop", records: ".nightshift", state: "ready" }] });
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("puts the models a call names first and keeps the rest as they stand, for one project when it names one", async () => {
    withModels({ ...NO_MODEL_PREFERENCES, connections: { "codex/sign-in": { order: ["gpt-tiny"], hidden: [], disabled: [] } } });
    const call = await start();
    const all = await call("models.order", { host: "codex", models: ["gpt-small"] });
    expect(all.result).toEqual({ connection: "codex/sign-in", order: ["gpt-small", "gpt-tiny", "gpt-large"] });
    await call("models.order", { host: "codex", models: ["gpt-large"], projectId: "p1" });
    expect(saved.at(-1)).toEqual({ models: { projects: { p1: { "codex/sign-in": ["gpt-large", "gpt-small", "gpt-tiny"] } } } });
  });

  it("refuses a model, a connection and a project there is none of, and saves nothing", async () => {
    const call = await start();
    const model = await call("models.order", { host: "codex", models: ["gpt-smal"] });
    expect(model.detail).toContain("gpt-small");
    const connection = await call("models.order", { host: "codex", connection: "api-key", models: ["gpt-small"] });
    expect(connection.detail).toContain("sign-in");
    const project = await call("models.order", { host: "codex", models: ["gpt-small"], projectId: "shop" });
    expect(project.detail).toContain("p1 (Shop)");
    expect(saved).toEqual([]);
  });

  it("hides a model beside those already hidden, and leaves whether it is offered alone", async () => {
    withModels({ ...NO_MODEL_PREFERENCES, connections: { "codex/sign-in": { order: [], hidden: ["gpt-tiny"], disabled: [] } } });
    const call = await start();
    await call("models.show", { host: "codex", model: "gpt-small", shown: false });
    expect(saved).toEqual([{ models: { connections: { "codex/sign-in": { hidden: ["gpt-tiny", "gpt-small"] } } } }]);
  });

  it("keeps the models hidden in another tab since the settings were read here", async () => {
    const call = await start();
    withModels({ ...NO_MODEL_PREFERENCES, connections: { "codex/sign-in": { order: [], hidden: ["gpt-tiny"], disabled: [] } } });
    await call("models.show", { host: "codex", model: "gpt-small", shown: false });
    expect(saved).toEqual([{ models: { connections: { "codex/sign-in": { hidden: ["gpt-tiny", "gpt-small"] } } } }]);
  });

  it("saves the attachment limit in bytes, and none for 0", async () => {
    const call = await start();
    await call("attachments.set", { megabytes: 0.5 });
    await call("attachments.set", { megabytes: 0 });
    expect(saved).toEqual([{ attachments: { maxBytes: 500_000 } }, { attachments: { maxBytes: null } }]);
  });

  it("sets what schedules run on, takes it back, and refuses a seat it cannot read in full or that is not there to run on", async () => {
    const call = await start();
    await call("scheduleAgent.set", { seat: "codex model gpt-small" });
    await call("scheduleAgent.reset", {});
    const refused = await call("scheduleAgent.set", { seat: "codex gpt-small" });
    expect(refused.status).toBe("failed");
    const missing = await call("scheduleAgent.set", { seat: "claude" });
    expect(missing.detail).toContain("codex/sign-in");
    expect(scheduledOn).toEqual(["codex model gpt-small", null]);
  });
});
