import type { VoiceEngineId } from "@contracts/settings";

/**
 * The port every voice engine sits behind: one part hears speech and gives back words, the other
 * speaks text. The screens know only this port; an engine is an adapter for it.
 */

/** Why listening ended when it did not end by itself or by the person's hand. */
export const LISTEN_PROBLEMS = {
  /** The browser, or the person in its prompt, keeps the microphone from this page. */
  blocked: "blocked",
  /** No microphone is connected, or it cannot be opened. */
  noMicrophone: "no-microphone",
  /** The engine's speech service cannot be reached. */
  network: "network",
  /** The engine does not recognise speech in the language asked for. */
  language: "language",
  /** The engine failed for a reason of its own. */
  failed: "failed",
} as const;
export type ListenProblem = (typeof LISTEN_PROBLEMS)[keyof typeof LISTEN_PROBLEMS];

/** Why reading aloud ended before the text was spoken. */
export const SPEAK_PROBLEMS = {
  /** The browser lets a page speak only after the person has clicked or typed in it. */
  blocked: "blocked",
  /** The engine's voice service cannot be reached. */
  network: "network",
  /** The engine has no voice for the language asked for. */
  language: "language",
  /** The engine failed for a reason of its own. */
  failed: "failed",
} as const;
export type SpeakProblem = (typeof SPEAK_PROBLEMS)[keyof typeof SPEAK_PROBLEMS];

export interface ListenRequest {
  /** The language spoken, as a tag such as `ar` or `en-GB`. */
  readonly language: string;
  /** Called with each stretch of words the engine has settled on, in the order they were spoken. */
  readonly onWords: (words: string) => void;
  /** Called with the words the engine is still making up its mind about; empty once they settle. */
  readonly onHearing: (words: string) => void;
  /** Called once, when listening is over: null when it simply ended, or what went wrong. */
  readonly onEnd: (problem: ListenProblem | null) => void;
}

/** A listening in progress. After either call, `onEnd` still arrives once. */
export interface Listening {
  /** Stop hearing and deliver the words heard so far. */
  readonly finish: () => void;
  /** Stop at once and drop what was not yet settled. */
  readonly cancel: () => void;
}

export interface SpeechRecognizer {
  readonly listen: (request: ListenRequest) => Listening;
}

/** One voice an engine can read in. */
export interface Voice {
  /** The engine's own name for the voice, kept in the settings. */
  readonly id: string;
  readonly name: string;
  /** The language it speaks, as a tag. */
  readonly language: string;
  /** False when the engine sends the text to a service to be spoken. */
  readonly onDevice: boolean;
}

export interface SpeakRequest {
  readonly text: string;
  readonly language: string;
  /** A voice's id, or null for the engine's own choice for the language. */
  readonly voiceId: string | null;
  /** Called once, when the text has been spoken or speaking failed; never after `cancel`. */
  readonly onEnd: (problem: SpeakProblem | null) => void;
}

export interface Speaking {
  readonly cancel: () => void;
}

export interface SpeechSynthesizer {
  readonly voices: () => readonly Voice[];
  /** Tells `listener` whenever the engine's voices change; returns how to stop being told. */
  readonly onVoicesChange: (listener: () => void) => () => void;
  readonly speak: (request: SpeakRequest) => Speaking;
}

/** One engine. A part is null where the engine cannot do it in this browser. */
export interface VoiceEngine {
  readonly id: VoiceEngineId;
  readonly recognizer: SpeechRecognizer | null;
  readonly synthesizer: SpeechSynthesizer | null;
}
