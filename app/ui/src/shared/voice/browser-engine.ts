import { VOICE_ENGINES } from "@contracts/settings";
import { reportError } from "../api/report-error";
import { LISTEN_PROBLEMS, SPEAK_PROBLEMS, type ListenProblem, type ListenRequest, type Listening, type SpeakProblem, type SpeakRequest, type Speaking, type SpeechRecognizer, type SpeechSynthesizer, type VoiceEngine } from "./port";

/** The browser's speech recognition, as far as this adapter uses it. */
interface BrowserRecognition {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  onresult: ((event: SpeechRecognitionEvent) => void) | null;
  onerror: ((event: SpeechRecognitionErrorEvent) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
  abort: () => void;
}

/** The parts of a browser window the engine is made from; a browser may lack any of them. */
export interface SpeechScope {
  readonly SpeechRecognition?: new () => BrowserRecognition;
  readonly webkitSpeechRecognition?: new () => BrowserRecognition;
  readonly speechSynthesis?: SpeechSynthesis;
  readonly SpeechSynthesisUtterance?: typeof SpeechSynthesisUtterance;
}

/** The browser's error codes that are a problem to show; the rest end a listening quietly. */
const LISTEN_PROBLEM_OF: Readonly<Partial<Record<SpeechRecognitionErrorCode, ListenProblem>>> = {
  "not-allowed": LISTEN_PROBLEMS.blocked,
  "service-not-allowed": LISTEN_PROBLEMS.blocked,
  "audio-capture": LISTEN_PROBLEMS.noMicrophone,
  network: LISTEN_PROBLEMS.network,
  "language-not-supported": LISTEN_PROBLEMS.language,
};

/** Silence and a stop asked for by the page are how a listening ends, never a failure. */
const QUIET_ENDS: ReadonlySet<SpeechRecognitionErrorCode> = new Set(["no-speech", "aborted"]);

const SPEAK_PROBLEM_OF: Readonly<Partial<Record<SpeechSynthesisErrorCode, SpeakProblem>>> = {
  "not-allowed": SPEAK_PROBLEMS.blocked,
  network: SPEAK_PROBLEMS.network,
  "language-unavailable": SPEAK_PROBLEMS.language,
  "voice-unavailable": SPEAK_PROBLEMS.language,
};

/** A cancel asked for by the page, or by another utterance taking over, ends a reading quietly. */
const QUIET_SPEAK_ENDS: ReadonlySet<SpeechSynthesisErrorCode> = new Set(["canceled", "interrupted"]);

const recognizerOf = (Recognition: new () => BrowserRecognition): SpeechRecognizer => ({
  listen: (request: ListenRequest): Listening => {
    const recognition = new Recognition();
    let problem: ListenProblem | null = null;
    let settled = 0;
    recognition.lang = request.language;
    recognition.continuous = true;
    recognition.interimResults = true;
    recognition.onresult = (event) => {
      let hearing = "";
      for (let index = Math.max(settled, event.resultIndex); index < event.results.length; index += 1) {
        const result = event.results[index];
        const words = result?.[0]?.transcript ?? "";
        if (result?.isFinal === true) {
          settled = index + 1;
          if (words.trim() !== "") request.onWords(words.trim());
        } else {
          hearing += words;
        }
      }
      request.onHearing(hearing.trim());
    };
    recognition.onerror = (event) => {
      if (QUIET_ENDS.has(event.error)) return;
      problem = LISTEN_PROBLEM_OF[event.error] ?? LISTEN_PROBLEMS.failed;
    };
    recognition.onend = () => {
      request.onHearing("");
      request.onEnd(problem);
    };
    try {
      recognition.start();
    } catch (cause) {
      // The browser refuses a start it cannot honour; the listening is over before it began.
      reportError(cause, "voice:listen");
      queueMicrotask(() => { request.onEnd(LISTEN_PROBLEMS.failed); });
    }
    return {
      finish: () => { recognition.stop(); },
      cancel: () => { recognition.abort(); },
    };
  },
});

/**
 * The stretches a text is spoken in, one sentence each: a browser cuts a long single utterance
 * short, and a reading stopped between sentences stops sooner.
 */
const sentencesOf = (text: string, language: string): string[] => {
  let segmenter: Intl.Segmenter;
  try {
    segmenter = new Intl.Segmenter(language, { granularity: "sentence" });
  } catch (cause) {
    if (!(cause instanceof RangeError)) throw cause;
    // A tag the browser cannot segment by is segmented by its own default rules.
    segmenter = new Intl.Segmenter(undefined, { granularity: "sentence" });
  }
  return [...segmenter.segment(text)].map((part) => part.segment.trim()).filter((part) => part !== "");
};

const synthesizerOf = (synthesis: SpeechSynthesis, Utterance: typeof SpeechSynthesisUtterance): SpeechSynthesizer => ({
  voices: () => synthesis.getVoices().map((voice) => ({ id: voice.voiceURI, name: voice.name, language: voice.lang.replaceAll("_", "-"), onDevice: voice.localService })),
  onVoicesChange: (listener) => {
    synthesis.addEventListener("voiceschanged", listener);
    return () => { synthesis.removeEventListener("voiceschanged", listener); };
  },
  speak: (request: SpeakRequest): Speaking => {
    const sentences = sentencesOf(request.text, request.language);
    const voice = request.voiceId === null ? undefined : synthesis.getVoices().find((candidate) => candidate.voiceURI === request.voiceId);
    let over = false;
    const end = (problem: SpeakProblem | null) => {
      if (over) return;
      over = true;
      request.onEnd(problem);
    };
    const speakFrom = (index: number) => {
      const sentence = sentences[index];
      if (sentence === undefined) {
        end(null);
        return;
      }
      const utterance = new Utterance(sentence);
      utterance.lang = request.language;
      if (voice !== undefined) utterance.voice = voice;
      utterance.onend = () => { if (!over) speakFrom(index + 1); };
      utterance.onerror = (event) => {
        if (QUIET_SPEAK_ENDS.has(event.error)) return;
        end(SPEAK_PROBLEM_OF[event.error] ?? SPEAK_PROBLEMS.failed);
      };
      synthesis.speak(utterance);
    };
    // Whatever the page was still saying gives way to this text.
    synthesis.cancel();
    speakFrom(0);
    return {
      cancel: () => {
        if (over) return;
        over = true;
        synthesis.cancel();
      },
    };
  },
});

/** The browser's own speech engine, made from whatever speech support `scope` has. */
export const browserEngine = (scope: SpeechScope): VoiceEngine => {
  const Recognition = scope.SpeechRecognition ?? scope.webkitSpeechRecognition;
  const { speechSynthesis: synthesis, SpeechSynthesisUtterance: Utterance } = scope;
  return {
    id: VOICE_ENGINES.browser,
    recognizer: Recognition === undefined ? null : recognizerOf(Recognition),
    synthesizer: synthesis === undefined || Utterance === undefined ? null : synthesizerOf(synthesis, Utterance),
  };
};
