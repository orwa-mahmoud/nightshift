import { VOICE_ENGINES } from "@contracts/settings";
import type { VoiceEngines } from "@shared/voice/context";
import type { ListenProblem, ListenRequest, SpeakProblem, SpeakRequest, Voice } from "@shared/voice/port";

interface FakeListening {
  readonly request: ListenRequest;
  over: boolean;
  /** Told to stop at once, so it hands over no more words. */
  dropped: boolean;
}

interface FakeSpeaking {
  readonly request: SpeakRequest;
  over: boolean;
}

/**
 * An engine behind the voice port that hears what a test says and records what it is asked to
 * speak. A part switched off is a browser without it; with `slowToEnd`, a listening told to end is
 * over only once the test says so, as in a real browser.
 */
export const fakeVoiceEngine = (parts: { readonly hears?: boolean; readonly speaks?: boolean; readonly slowToEnd?: boolean; readonly voices?: readonly Voice[] } = {}) => {
  const listenings: FakeListening[] = [];
  const speakings: FakeSpeaking[] = [];
  const hearing = (): FakeListening => {
    const open = listenings.find((listening) => !listening.over);
    if (open === undefined) throw new Error("the fake engine is not listening");
    return open;
  };
  const endListening = (listening: FakeListening, problem: ListenProblem | null): void => {
    if (listening.over) return;
    listening.over = true;
    listening.request.onEnd(problem);
  };
  const engines: VoiceEngines = {
    [VOICE_ENGINES.browser]: {
      id: VOICE_ENGINES.browser,
      recognizer:
        parts.hears === false
          ? null
          : {
              listen: (request) => {
                const listening: FakeListening = { request, over: false, dropped: false };
                listenings.push(listening);
                const end = () => { if (parts.slowToEnd !== true) endListening(listening, null); };
                return { finish: end, cancel: () => { listening.dropped = true; end(); } };
              },
            },
      synthesizer:
        parts.speaks === false
          ? null
          : {
              voices: () => parts.voices ?? [],
              onVoicesChange: () => () => undefined,
              speak: (request) => {
                const speaking: FakeSpeaking = { request, over: false };
                speakings.push(speaking);
                return { cancel: () => { speaking.over = true; } };
              },
            },
    },
  };
  return {
    engines,
    /** Every language a listening was opened in, in order. */
    heardIn: (): string[] => listenings.map((listening) => listening.request.language),
    isListening: (): boolean => listenings.some((listening) => !listening.over),
    /** The person says `words`, and the engine settles on them. */
    say: (words: string): void => {
      const { request, dropped } = hearing();
      if (!dropped) request.onWords(words);
    },
    /** The listening ends by itself, or with a problem. */
    endListening: (problem: ListenProblem | null = null): void => { endListening(hearing(), problem); },
    /** Every text the engine was asked to speak, in order. */
    spoken: (): string[] => speakings.map((speaking) => speaking.request.text),
    /** The requests still being spoken: not finished and not cancelled. */
    speaking: (): SpeakRequest[] => speakings.filter((speaking) => !speaking.over).map((speaking) => speaking.request),
    /** The text being spoken reaches its end, or fails. */
    finishSpeaking: (problem: SpeakProblem | null = null): void => {
      const open = speakings.find((speaking) => !speaking.over);
      if (open === undefined) throw new Error("the fake engine is not speaking");
      open.over = true;
      open.request.onEnd(problem);
    },
  };
};
