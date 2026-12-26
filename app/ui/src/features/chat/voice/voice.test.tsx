import { overviewOf } from "../../../../test/agents";
import type { SessionDetail, TranscriptEntry } from "@contracts/chat";
import { DEFAULT_VOICE, type AppSettings, type VoicePatch, type VoiceSettings } from "@contracts/settings";
import { i18n } from "@core/i18n";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { VoiceEnginesProvider } from "@shared/voice/context";
import { LISTEN_PROBLEMS } from "@shared/voice/port";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { fakeVoiceEngine } from "../../../../test/fake-voice-engine";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { ChatView } from "../ChatView";

const HISTORY: readonly TranscriptEntry[] = [
  { kind: "message", role: "person", host: null, at: "2026-12-06T05:00:00Z", text: "Which shifts ended?" },
  { kind: "message", role: "agent", host: "claude", at: "2026-12-06T05:00:05Z", text: "Two shifts ended." },
];
const ANSWER: TranscriptEntry = { kind: "message", role: "agent", host: "claude", at: "2026-12-06T05:02:00Z", text: "The **tidy** shift is still going." };
const GRANTED: VoiceSettings = { ...DEFAULT_VOICE, consent: { browser: "granted" } };

let voice: VoiceSettings;
let entries: TranscriptEntry[];
let saved: VoicePatch[];
let refuseSave: boolean;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const detail = (): SessionDetail => ({
  session: { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Which shifts ended?", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt: "2026-12-06T05:00:00Z", character: { character: null, from: null } },
  entries,
  pending: [],
  events: [],
  lastSeq: 0,
  turn: 0,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
});

type Fake = ReturnType<typeof fakeVoiceEngine>;

const start = (fake: Fake, dir: "ltr" | "rtl" = "ltr") =>
  renderWithProviders(
    <MemoryRouter>
      <VoiceEnginesProvider engines={fake.engines}>
        <ChatView sessionId="s1" place="page" />
      </VoiceEnginesProvider>
    </MemoryRouter>,
    { dir },
  );

const composer = () => screen.findByRole("textbox");
const microphone = () => screen.getByTestId("dictate");

describe("speaking a message and hearing the answer", () => {
  beforeEach(() => {
    voice = GRANTED;
    entries = [...HISTORY];
    saved = [];
    refuseSave = false;
    stubFetch(({ url, method, body }) => {
      if (url === "/api/settings" && method === "PUT") {
        if (refuseSave) return json({ error: "internal" }, 500);
        const patch = (body as { voice: VoicePatch }).voice;
        saved.push(patch);
        const answer = patch.consent?.browser;
        voice = { ...voice, consent: typeof answer === "string" ? { browser: answer } : {} };
        return json({ settings: { voice } as AppSettings, hasOwnBackground: false });
      }
      if (url === "/api/settings") return json({ settings: { voice } as AppSettings, hasOwnBackground: false });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [detail().session] });
      if (url === "/api/agents") return json(overviewOf([]));
      if (method === "POST" && url.endsWith("/messages")) {
        entries = [...entries, { kind: "message", role: "person", host: null, at: "2026-12-06T05:01:00Z", text: "And the rest?" }, ANSWER];
        return new Response(null, { status: 204 });
      }
      return json(detail());
    });
  });

  afterEach(async () => {
    vi.unstubAllGlobals();
    await i18n.changeLanguage("en");
  });

  it("puts dictated English into the composer while the microphone is held, and leaves it to edit", async () => {
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    expect(fake.isListening()).toBe(true);
    expect(fake.heardIn()[0]).toMatch(/^en\b/);
    act(() => { fake.say("Open the decisions"); });
    act(() => { fake.say("for tonight"); });
    fireEvent.pointerUp(microphone(), { pointerId: 1 });
    expect(fake.isListening()).toBe(false);
    expect(box).toHaveValue("Open the decisions for tonight");
    await userEvent.type(box, ", please");
    expect(box).toHaveValue("Open the decisions for tonight, please");
  });

  it("dictates Arabic when the app is in Arabic, after what is already written", async () => {
    await i18n.changeLanguage("ar");
    const fake = fakeVoiceEngine();
    start(fake, "rtl");
    const box = await composer();
    await userEvent.type(box, "مرحبا");
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.keyDown(microphone(), { key: " " });
    expect(fake.heardIn()).toEqual(["ar"]);
    act(() => { fake.say("افتح القرارات"); });
    fireEvent.keyUp(microphone(), { key: " " });
    expect(fake.isListening()).toBe(false);
    expect(box).toHaveValue("مرحبا افتح القرارات");
    await userEvent.type(box, " الآن");
    expect(box).toHaveValue("مرحبا افتح القرارات الآن");
  });

  it("listens in the language the person picked instead of the app's", async () => {
    voice = { ...GRANTED, language: "ar-SA" };
    const fake = fakeVoiceEngine();
    start(fake);
    await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    expect(fake.heardIn()).toEqual(["ar-SA"]);
  });

  it("keeps listening hands-free through a silence until it is switched off", async () => {
    voice = { ...GRANTED, mode: "hands-free" };
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    await userEvent.click(microphone());
    act(() => { fake.say("First thought"); });
    act(() => { fake.endListening(); });
    expect(fake.isListening()).toBe(true);
    act(() => { fake.say("second thought"); });
    await userEvent.click(microphone());
    expect(fake.isListening()).toBe(false);
    expect(microphone()).toHaveAttribute("aria-pressed", "false");
    expect(box).toHaveValue("First thought second thought");
  });

  it("hears once when the microphone is pressed again before the browser has ended the first listening", async () => {
    const fake = fakeVoiceEngine({ slowToEnd: true });
    start(fake);
    await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    fireEvent.pointerUp(microphone(), { pointerId: 1 });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    expect(fake.heardIn()).toHaveLength(1);
    act(() => { fake.endListening(); });
    expect(fake.isListening()).toBe(true);
    expect(fake.heardIn()).toHaveLength(2);
    fireEvent.pointerUp(microphone(), { pointerId: 1 });
    act(() => { fake.endListening(); });
    expect(fake.isListening()).toBe(false);
  });

  it("keeps the words still being made out when the panel closes", async () => {
    const fake = fakeVoiceEngine({ slowToEnd: true });
    const { unmount } = start(fake);
    await userEvent.type(await composer(), "Open");
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    unmount();
    act(() => { fake.say("the decisions"); });
    act(() => { fake.endListening(); });
    start(fake);
    expect(await composer()).toHaveValue("Open the decisions");
    expect(fake.isListening()).toBe(false);
  });

  it("asks before the first use, and a refusal leaves the microphone off with the reason", async () => {
    voice = DEFAULT_VOICE;
    const fake = fakeVoiceEngine();
    start(fake);
    await composer();
    await userEvent.click(microphone());
    expect(fake.heardIn()).toEqual([]);
    const question = screen.getByTestId("dictate-consent");
    expect(question).toHaveTextContent(i18n.t("voice.dictate.consent.where.browser", { ns: "chat" }));
    await userEvent.click(screen.getByRole("button", { name: i18n.t("voice.dictate.consent.refuse", { ns: "chat" }) }));
    await waitFor(() => { expect(saved).toEqual([{ consent: { browser: "refused" } }]); });
    const reason = i18n.t("voice.dictate.consent.refused", { ns: "chat", engine: i18n.t("voice.engines.browser", { ns: "chat" }) });
    await waitFor(() => { expect(screen.getByTestId("dictate-status")).toHaveTextContent(reason); });
    expect(microphone()).toHaveAccessibleDescription(reason);
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    await userEvent.click(microphone());
    expect(fake.heardIn()).toEqual([]);
    expect(screen.getByTestId("dictate-consent")).toBeInTheDocument();
  });

  it("hears once the person allows it, and remembers the answer for the engine", async () => {
    voice = DEFAULT_VOICE;
    const fake = fakeVoiceEngine();
    start(fake);
    await composer();
    await userEvent.click(microphone());
    await userEvent.click(screen.getByRole("button", { name: i18n.t("voice.dictate.consent.allow", { ns: "chat" }) }));
    await waitFor(() => { expect(saved).toEqual([{ consent: { browser: "granted" } }]); });
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    expect(fake.isListening()).toBe(true);
  });

  it("gives the focus back to the microphone once the question is answered from the keyboard", async () => {
    voice = DEFAULT_VOICE;
    start(fakeVoiceEngine());
    await composer();
    microphone().focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => { expect(screen.getByTestId("dictate-consent")).toHaveFocus(); });
    await userEvent.tab();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: i18n.t("voice.dictate.consent.allow", { ns: "chat" }) })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => { expect(saved).toEqual([{ consent: { browser: "granted" } }]); });
    await waitFor(() => { expect(microphone()).toHaveFocus(); });
  });

  it("keeps the microphone off and says so when the answer cannot be saved", async () => {
    voice = DEFAULT_VOICE;
    refuseSave = true;
    const fake = fakeVoiceEngine();
    start(fake);
    await composer();
    await userEvent.click(microphone());
    await userEvent.click(screen.getByRole("button", { name: i18n.t("voice.dictate.consent.allow", { ns: "chat" }) }));
    await waitFor(() => { expect(screen.getByTestId("dictate-status")).toHaveTextContent(i18n.t("voice.dictate.saveFailed", { ns: "chat" })); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    expect(fake.heardIn()).toEqual([]);
  });

  it("says why dictation stopped when the browser blocks the microphone", async () => {
    const fake = fakeVoiceEngine();
    start(fake);
    await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    fireEvent.pointerDown(microphone(), { button: 0, pointerId: 1 });
    act(() => { fake.endListening(LISTEN_PROBLEMS.blocked); });
    expect(screen.getByTestId("dictate-status")).toHaveTextContent(i18n.t("voice.dictate.problems.blocked", { ns: "chat" }));
    expect(microphone()).toHaveAttribute("aria-pressed", "false");
    expect(fake.isListening()).toBe(false);
  });

  it("shows the microphone and read aloud as unavailable, with the reason, in a browser without speech", async () => {
    const fake = fakeVoiceEngine({ hears: false, speaks: false });
    start(fake);
    await screen.findByText("Two shifts ended.");
    expect(microphone()).toHaveAttribute("aria-disabled", "true");
    expect(microphone()).toHaveAccessibleDescription(i18n.t("voice.dictate.unavailable", { ns: "chat" }));
    await userEvent.click(microphone());
    expect(screen.queryByTestId("dictate-consent")).not.toBeInTheDocument();
    const readAloud = screen.getByTestId("read-aloud");
    expect(readAloud).toHaveAttribute("aria-disabled", "true");
    expect(readAloud).toHaveAccessibleDescription(i18n.t("voice.read.unavailable", { ns: "chat" }));
    await userEvent.click(readAloud);
    expect(fake.spoken()).toEqual([]);
  });

  it("reads an answer aloud in the active language, and stops", async () => {
    const fake = fakeVoiceEngine();
    start(fake);
    await screen.findByText("Two shifts ended.");
    await userEvent.click(screen.getByTestId("read-aloud"));
    expect(fake.speaking()).toMatchObject([{ text: "Two shifts ended.", language: expect.stringMatching(/^en\b/) as string }]);
    expect(screen.getByTestId("read-aloud")).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(screen.getByTestId("read-aloud"));
    expect(fake.speaking()).toEqual([]);
    expect(screen.getByTestId("read-aloud")).toHaveAttribute("aria-pressed", "false");
  });

  it("stops reading once no conversation is on the page to stop it from", async () => {
    const fake = fakeVoiceEngine();
    const { unmount } = start(fake);
    await screen.findByText("Two shifts ended.");
    await userEvent.click(screen.getByTestId("read-aloud"));
    vi.useFakeTimers();
    unmount();
    expect(fake.speaking()).toHaveLength(1);
    vi.runAllTimers();
    vi.useRealTimers();
    expect(fake.speaking()).toEqual([]);
  });

  it("reads in the voice the person picked for the language", async () => {
    voice = { ...GRANTED, language: "ar-SA", voices: { "ar-SA": "urn:majed" } };
    const voices = [
      { id: "urn:tarik", name: "Tarik", language: "ar-SA", onDevice: true },
      { id: "urn:majed", name: "Majed", language: "ar-SA", onDevice: true },
    ];
    const fake = fakeVoiceEngine({ voices });
    start(fake);
    await screen.findByText("Two shifts ended.");
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    await userEvent.click(screen.getByTestId("read-aloud"));
    expect(fake.speaking()).toMatchObject([{ language: "ar-SA", voiceId: "urn:majed" }]);
  });

  it("reads each answer as it arrives when that is switched on, never the history, and skips and stops", async () => {
    voice = { ...GRANTED, autoRead: true };
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await screen.findByText("Two shifts ended.");
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    expect(fake.spoken()).toEqual([]);
    await userEvent.click(screen.getByTestId("read-aloud"));
    await userEvent.type(box, "And the rest?{Enter}");
    await screen.findByText(ANSWER.text);
    await waitFor(() => { expect(screen.getByTestId("reading-bar")).toHaveTextContent(i18n.t("voice.read.waiting", { ns: "chat", count: 1 })); });
    expect(fake.speaking()).toMatchObject([{ text: "Two shifts ended." }]);
    await userEvent.click(screen.getByRole("button", { name: i18n.t("voice.read.skip", { ns: "chat" }) }));
    expect(fake.speaking()).toMatchObject([{ text: "The tidy shift is still going." }]);
    expect(fake.spoken()).toEqual(["Two shifts ended.", "The tidy shift is still going."]);
    const [, stop] = screen.getAllByRole("button", { name: i18n.t("voice.read.stop", { ns: "chat" }) });
    if (stop === undefined) throw new Error("the reading bar's stop is missing");
    await userEvent.click(stop);
    expect(fake.speaking()).toEqual([]);
  });

  it("leaves an arriving answer to the window that reads it already", async () => {
    voice = { ...GRANTED, autoRead: true };
    const asked: string[] = [];
    const locks = { request: (name: string, _: unknown, granted: (lock: null) => unknown) => {
      asked.push(name);
      return Promise.resolve(granted(null));
    } };
    Object.defineProperty(navigator, "locks", { value: locks, configurable: true });
    onTestFinished(() => { Reflect.deleteProperty(navigator, "locks"); });
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await screen.findByText("Two shifts ended.");
    await userEvent.type(box, "And the rest?{Enter}");
    await screen.findByText(ANSWER.text);
    await waitFor(() => { expect(asked).toHaveLength(1); });
    expect(fake.spoken()).toEqual([]);
  });

  it("does not read an arriving answer when reading answers is switched off", async () => {
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await screen.findByText("Two shifts ended.");
    await userEvent.type(box, "And the rest?{Enter}");
    await screen.findByText(ANSWER.text);
    expect(fake.spoken()).toEqual([]);
  });

  it("stops hearing while an answer is read aloud, and hears again after it", async () => {
    voice = { ...GRANTED, mode: "hands-free", autoRead: true };
    const fake = fakeVoiceEngine();
    start(fake);
    const box = await composer();
    await waitFor(() => { expect(microphone()).toHaveAttribute("aria-pressed", "false"); });
    await userEvent.click(microphone());
    act(() => { fake.say("And the rest?"); });
    await userEvent.type(box, "{Enter}");
    await waitFor(() => { expect(fake.speaking()).toHaveLength(1); });
    await waitFor(() => { expect(fake.isListening()).toBe(false); });
    act(() => { fake.finishSpeaking(); });
    await waitFor(() => { expect(fake.isListening()).toBe(true); });
  });
});
