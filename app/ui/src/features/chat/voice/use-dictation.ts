import { VOICE_CONSENTS, type VoiceConsent, type VoiceEngineId, type VoiceMode } from "@contracts/settings";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { useReader, useReaderState, useSpeechLanguage, useVoiceEngine, useVoiceSettings } from "@shared/voice/context";
import { LISTEN_PROBLEMS, type ListenProblem, type Listening } from "@shared/voice/port";
import { useEffect, useRef, useState } from "react";

/**
 * A listening that ends by itself sooner than this, having heard nothing, means the engine cannot
 * hold one open; starting it again would only spin.
 */
const TOO_SOON_MS = 1_000;

export interface Dictation {
  readonly engine: VoiceEngineId;
  /** False where the engine cannot hear in this browser. */
  readonly available: boolean;
  /** The person's answer to sending their voice to the engine; undefined until they give one. */
  readonly consent: VoiceConsent | undefined;
  readonly mode: VoiceMode;
  readonly language: string;
  readonly listening: boolean;
  /** Waiting for a reading aloud to end before hearing again. */
  readonly paused: boolean;
  /** The words the engine is still making up its mind about. */
  readonly hearing: string;
  readonly problem: ListenProblem | null;
  /** The consent question is open. */
  readonly asking: boolean;
  /** The person refused on this screen, so the reason is spelled out. */
  readonly refusedHere: boolean;
  /** The answer to the consent question could not be kept. */
  readonly saveFailed: boolean;
  /** Start hearing; asks for consent first when the person has not given it. */
  readonly begin: () => void;
  /** Stop hearing and keep the words heard so far. */
  readonly end: () => void;
  readonly toggle: () => void;
  readonly ask: () => void;
  readonly answer: (consent: VoiceConsent) => void;
}

/**
 * Dictation into one composer: hears through the chosen engine in the speech language and hands
 * each settled stretch of words to `onWords`. Hearing lasts until the person ends it, and waits
 * while an answer is read aloud so the app never dictates its own voice.
 */
export const useDictation = (onWords: (words: string) => void): Dictation => {
  const voice = useVoiceSettings();
  const engine = useVoiceEngine();
  const language = useSpeechLanguage();
  const reader = useReader();
  const reading = useReaderState(reader).current !== null;
  const update = useUpdateSettings();
  const consent = voice.consent[engine.id];
  const [listening, setListening] = useState(false);
  const [paused, setPaused] = useState(false);
  const [hearing, setHearing] = useState("");
  const [problem, setProblem] = useState<ListenProblem | null>(null);
  const [asking, setAsking] = useState(false);
  const [refusedHere, setRefusedHere] = useState(false);
  /** The listening the engine has open: it stays until the engine says it is over, a while after it is told to end. */
  const session = useRef<Listening | null>(null);
  /** The open one was told to end, so one asked for since begins when it is over, however short it was. */
  const ending = useRef(false);
  /** The person wants to be heard: held down, or switched on. */
  const wanted = useRef(false);
  const waiting = useRef(false);
  const latest = useRef({ onWords, language, recognizer: engine.recognizer });
  latest.current = { onWords, language, recognizer: engine.recognizer };

  function listen(): void {
    const { recognizer } = latest.current;
    // Two at once would each hand over the same words.
    if (recognizer === null || session.current !== null) return;
    const startedAt = Date.now();
    let heard = false;
    setProblem(null);
    setListening(true);
    session.current = recognizer.listen({
      language: latest.current.language,
      onWords: (words) => {
        heard = true;
        latest.current.onWords(words);
      },
      onHearing: (words) => {
        if (words !== "") heard = true;
        setHearing(words);
      },
      onEnd: (cause) => {
        const wasTold = ending.current;
        ending.current = false;
        session.current = null;
        setHearing("");
        if (cause === null && wanted.current && !waiting.current && (wasTold || heard || Date.now() - startedAt >= TOO_SOON_MS)) {
          listen();
          return;
        }
        setListening(false);
        if (waiting.current) return;
        if (cause !== null) setProblem(cause);
        else if (wanted.current) setProblem(LISTEN_PROBLEMS.failed);
        wanted.current = false;
      },
    });
  }

  const begin = (): void => {
    if (latest.current.recognizer === null || wanted.current) return;
    if (consent !== VOICE_CONSENTS.granted) {
      setAsking(true);
      return;
    }
    wanted.current = true;
    // Speaking over a reading is how a person interrupts it.
    reader?.stop();
    listen();
  };

  const end = (): void => {
    if (!wanted.current) return;
    wanted.current = false;
    waiting.current = false;
    setPaused(false);
    if (session.current === null) return;
    ending.current = true;
    session.current.finish();
  };

  useEffect(() => {
    if (reading && session.current !== null) {
      waiting.current = true;
      setPaused(true);
      ending.current = true;
      session.current.cancel();
    } else if (!reading && waiting.current) {
      waiting.current = false;
      setPaused(false);
      if (wanted.current) listen();
    }
    // `listen` reads everything else through refs, so only a reading starting or ending runs this.
  }, [reading]);

  useEffect(
    () => () => {
      wanted.current = false;
      // The words still being made out are heard to their end, and kept with the text.
      session.current?.finish();
    },
    [],
  );

  return {
    engine: engine.id,
    available: engine.recognizer !== null,
    consent,
    mode: voice.mode,
    language,
    listening,
    paused,
    hearing,
    problem,
    asking,
    refusedHere,
    saveFailed: update.isError,
    begin,
    end,
    toggle: () => {
      if (wanted.current) end();
      else begin();
    },
    ask: () => { setAsking(true); },
    answer: (choice) => {
      setAsking(false);
      setRefusedHere(choice === VOICE_CONSENTS.refused);
      update.mutate({ voice: { consent: { [engine.id]: choice } } });
    },
  };
};
