import { ACTION_KINDS } from "@contracts/catalog";
import { FOLLOW_APP_LANGUAGE, SPEECH_LANGUAGE, VOICE_ENGINES, VOICE_ID_MAX, VOICE_MODES, type SettingsPatch, type VoiceEngineId, type VoiceMode, type VoicePatch } from "@contracts/settings";
import { noneNamed, titled } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useVoices } from "@shared/voice/context";
import type { Voice } from "@shared/voice/port";
import { sameLanguage } from "@shared/voice/speech-language";

const speechLanguage = (value: unknown): string => {
  if (typeof value !== "string" || !SPEECH_LANGUAGE.test(value)) throw new Error(`the language must be a tag such as en or ar-SA, not ${JSON.stringify(value)}`);
  return value;
};

/** The engine's voice for `language` that `said` names, by its id or its name; taken as it is said while the engine lists none. */
const voiceNamed = (voices: readonly Voice[], language: string, said: string): string => {
  if (voices.length === 0) return said;
  const offered = voices.filter((voice) => sameLanguage(voice.language, language));
  const found = offered.find((voice) => voice.id === said) ?? offered.find((voice) => voice.name === said);
  if (found === undefined) throw noneNamed(`voice for ${language}`, said, offered.map((voice) => titled(voice.id, voice.name)));
  return found.id;
};

/**
 * The voice settings' actions: how the microphone works, the speech language, the engine, reading
 * answers as they arrive, and the voice for a language. Consent to send the person's voice to an
 * engine is theirs alone to give, on the screen that asks for it, so no action sets it.
 */
export const useVoiceActions = (save: (patch: SettingsPatch) => Promise<unknown>): void => {
  const voices = useVoices();

  useAction(
    () => ({
      descriptor: {
        key: "voice.set",
        kind: ACTION_KINDS.preference,
        description:
          "Set how dictation and reading aloud work: the speech engine, holding the microphone or hands-free, the speech language, and whether each answer is read aloud as it arrives. Name the parts to change.",
        arguments: {
          type: "object",
          properties: {
            engine: { type: "string", enum: Object.values(VOICE_ENGINES), description: "The speech engine." },
            mode: { type: "string", enum: Object.values(VOICE_MODES), description: "Hold the microphone while speaking, or switch it on and off." },
            language: { type: "string", description: `The language to dictate and read in, as a tag such as en or ar-SA, or ${FOLLOW_APP_LANGUAGE} to follow the app's language.` },
            autoRead: { type: "boolean", description: "Read each answer aloud as it arrives." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const voice: VoicePatch = {
          ...(args.engine === undefined ? {} : { engine: args.engine as VoiceEngineId }),
          ...(args.mode === undefined ? {} : { mode: args.mode as VoiceMode }),
          ...(args.language === undefined ? {} : { language: args.language === FOLLOW_APP_LANGUAGE ? null : speechLanguage(args.language) }),
          ...(args.autoRead === undefined ? {} : { autoRead: args.autoRead === true }),
        };
        if (Object.keys(voice).length === 0) throw new Error("name an engine, a mode, a language or autoRead to change");
        return save({ voice });
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "voice.pick",
        kind: ACTION_KINDS.preference,
        description: "Pick the voice answers are read in for one language, by the engine's own name for it; leave the voice out to go back to the engine's own choice.",
        arguments: {
          type: "object",
          properties: {
            language: { type: "string", description: "The language the voice reads, as a tag such as en or ar-SA." },
            voice: { type: "string", description: "The engine's name for the voice." },
          },
          required: ["language"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const picked = args.voice;
        if (picked !== undefined && (typeof picked !== "string" || picked === "" || picked.length > VOICE_ID_MAX)) {
          throw new Error(`the voice must be a name of 1 to ${String(VOICE_ID_MAX)} characters`);
        }
        const language = speechLanguage(args.language);
        return save({ voice: { voices: { [language]: picked === undefined ? null : voiceNamed(voices, language, picked) } } });
      },
    }),
    [save, voices],
  );
};
