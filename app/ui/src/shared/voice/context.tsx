import { DEFAULT_VOICE, VOICE_ENGINES, type VoiceEngineId, type VoiceSettings } from "@contracts/settings";
import { createContext, type ReactNode, useContext, useMemo, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { useSettings } from "../settings/use-settings";
import { browserEngine } from "./browser-engine";
import type { Voice, VoiceEngine } from "./port";
import { IDLE, Reader, type ReaderState } from "./reader";
import { speechLanguageOf, voiceFor } from "./speech-language";

/** Every engine the app has an adapter for, by the name the settings keep. The settings list exactly these. */
export type VoiceEngines = Readonly<Record<VoiceEngineId, VoiceEngine>>;

let shipped: VoiceEngines | undefined;

/** The engines of the window the app runs in, made on first use. */
const shippedEngines = (): VoiceEngines => {
  shipped ??= { [VOICE_ENGINES.browser]: browserEngine(window) };
  return shipped;
};

const EnginesContext = createContext<VoiceEngines | undefined>(undefined);

/** Puts other engines in place of the window's own for the screens inside it. */
export const VoiceEnginesProvider = ({ engines, children }: Readonly<{ engines: VoiceEngines; children: ReactNode }>) => (
  <EnginesContext.Provider value={engines}>{children}</EnginesContext.Provider>
);

/** The names of the engines a person can choose from. */
export const useVoiceEngineIds = (): readonly VoiceEngineId[] => {
  const engines = useContext(EnginesContext) ?? shippedEngines();
  return useMemo(() => Object.values(engines).map((engine) => engine.id), [engines]);
};

/** The person's voice settings; the app's defaults until theirs have loaded. */
export const useVoiceSettings = (): VoiceSettings => useSettings().data?.settings.voice ?? DEFAULT_VOICE;

/** The engine the person chose. */
export const useVoiceEngine = (): VoiceEngine => {
  const engines = useContext(EnginesContext) ?? shippedEngines();
  return engines[useVoiceSettings().engine];
};

/** The language to dictate and read in: the person's pick, or the app's language. */
export const useSpeechLanguage = (): string => {
  const { i18n } = useTranslation();
  return speechLanguageOf(useVoiceSettings().language, i18n.language, navigator.languages);
};

const NO_VOICES: readonly Voice[] = [];

/** The chosen engine's voices, kept current as the browser loads them. */
export const useVoices = (): readonly Voice[] => {
  const synthesizer = useVoiceEngine().synthesizer;
  const store = useMemo(() => {
    let cached = NO_VOICES;
    let key = "";
    return {
      subscribe: (listener: () => void) => synthesizer?.onVoicesChange(listener) ?? (() => undefined),
      snapshot: () => {
        const next = synthesizer?.voices() ?? NO_VOICES;
        const nextKey = next.map((voice) => voice.id).join("|");
        if (nextKey !== key) {
          key = nextKey;
          cached = next;
        }
        return cached;
      },
    };
  }, [synthesizer]);
  return useSyncExternalStore(store.subscribe, store.snapshot);
};

/** The voice a text in `language` is read in, by its id; null leaves the choice to the engine. */
export const useVoiceIdFor = (language: string): string | null => {
  const picked = useVoiceSettings().voices[language];
  return voiceFor(useVoices(), language, picked)?.id ?? null;
};

const readers = new WeakMap<VoiceEngine, Reader>();

/** The one reader of the chosen engine, shared by every screen in the window; null where the engine cannot speak. */
export const useReader = (): Reader | null => {
  const engine = useVoiceEngine();
  return useMemo(() => {
    if (engine.synthesizer === null) return null;
    const reader = readers.get(engine) ?? new Reader(engine.synthesizer);
    readers.set(engine, reader);
    return reader;
  }, [engine]);
};

const subscribeToNothing = (): (() => void) => () => undefined;
const idle = (): ReaderState => IDLE;

/** What the reader is reading and what waits behind it, kept current. */
export const useReaderState = (reader: Reader | null): ReaderState =>
  useSyncExternalStore(reader?.subscribe ?? subscribeToNothing, reader?.state ?? idle);
