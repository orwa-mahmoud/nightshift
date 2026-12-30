import type { SettingsResponse, VoicePatch } from "@contracts/settings";
import { DEFAULT_APPEARANCE, DEFAULT_ASSISTANT_PLACE, DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { SettingsPage } from "@features/settings/SettingsPage";
import { ActionCatalog } from "@shared/catalog/catalog";
import { VoiceEnginesProvider } from "@shared/voice/context";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeVoiceEngine } from "../../test/fake-voice-engine";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { Frame } from "./frame/Frame";

let current: SettingsResponse;
let saved: VoicePatch[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });

const VOICES = [
  { id: "urn:samantha", name: "Samantha", language: "en-US", onDevice: true },
  { id: "urn:majed", name: "Majed", language: "ar-SA", onDevice: true },
];

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ element: <Frame />, children: [{ path: "/settings", element: <SettingsPage /> }] }], { initialEntries: ["/settings?section=voice"] });
  renderWithProviders(
    <VoiceEnginesProvider engines={fakeVoiceEngine({ voices: VOICES }).engines}>
      <RouterProvider router={router} />
    </VoiceEnginesProvider>,
    { catalog },
  );
  return catalog;
};

describe("the voice settings", () => {
  beforeEach(() => {
    current = {
      settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: DEFAULT_ASSISTANT_PLACE, ...DEFAULT_APPEARANCE, voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
      hasOwnBackground: false,
    };
    saved = [];
    stubFetch(({ url, method, body }) => {
      if (url.includes("/api/settings") && method === "PUT") {
        const patch = (body as { voice: VoicePatch }).voice;
        saved.push(patch);
        const { voices, consent, ...rest } = patch;
        const kept = <V extends string>(entries: Readonly<Record<string, V | null | undefined>>): Record<string, V> =>
          Object.fromEntries(Object.entries(entries).filter((entry): entry is [string, V] => typeof entry[1] === "string"));
        const voice = { ...current.settings.voice, ...rest, voices: kept({ ...current.settings.voice.voices, ...voices }), consent: kept({ ...current.settings.voice.consent, ...consent }) };
        current = { ...current, settings: { ...current.settings, voice } };
        return json(current);
      }
      if (url.includes("/api/settings")) return json(current);
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("saves the microphone, reading answers and the consent as each is changed", async () => {
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Hands-free" }));
    await waitFor(() => { expect(saved).toEqual([{ mode: "hands-free" }]); });
    await userEvent.click(screen.getByRole("switch", { name: "Read answers aloud" }));
    await waitFor(() => { expect(saved).toContainEqual({ autoRead: true }); });
    await userEvent.click(screen.getByRole("radio", { name: "Refused" }));
    await waitFor(() => { expect(saved).toContainEqual({ consent: { browser: "refused" } }); });
    await userEvent.click(screen.getByRole("radio", { name: "Ask me first" }));
    await waitFor(() => { expect(saved).toContainEqual({ consent: { browser: null } }); });
  });

  it("offers only the engines that have an adapter", async () => {
    start();
    await screen.findByRole("radio", { name: "Hands-free" });
    await userEvent.click(screen.getByRole("combobox", { name: "Speech engine" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["The browser's own speech engine"]);
  });

  it("picks a speech language and a voice for it, and takes the same changes as an agent's calls", async () => {
    const catalog = start();
    await screen.findByRole("radio", { name: "Hands-free" });
    await userEvent.click(screen.getByRole("combobox", { name: "Speech language" }));
    await userEvent.click(await screen.findByRole("option", { name: /Arabic.*Saudi/ }));
    await waitFor(() => { expect(saved).toEqual([{ language: "ar-SA" }]); });
    await userEvent.click(await screen.findByRole("combobox", { name: "Voice for Arabic (Saudi Arabia)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Majed" }));
    await waitFor(() => { expect(saved).toContainEqual({ voices: { "ar-SA": "urn:majed" } }); });

    const refused = await catalog.execute({ key: "voice.set", args: { language: "../x" }, idempotencyKey: "a" });
    expect(refused.status).toBe("failed");
    const unknown = await catalog.execute({ key: "voice.pick", args: { language: "ar-SA", voice: "urn:samantha" }, idempotencyKey: "c" });
    expect(unknown).toMatchObject({ status: "failed", detail: expect.stringContaining("Majed") as unknown });
    expect(saved.at(-1)).toEqual({ voices: { "ar-SA": "urn:majed" } });
    const done = await catalog.execute({ key: "voice.pick", args: { language: "ar-SA" }, idempotencyKey: "b" });
    expect(done.status).toBe("executed");
    expect(saved.at(-1)).toEqual({ voices: { "ar-SA": null } });
    expect(catalog.describe("voice.consent")).toBeUndefined();
  });
});
