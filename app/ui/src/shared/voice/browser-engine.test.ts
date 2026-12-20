import { describe, expect, it, vi } from "vitest";
import { browserEngine, type SpeechScope } from "./browser-engine";
import { LISTEN_PROBLEMS, type ListenProblem } from "./port";

type Recognition = InstanceType<NonNullable<SpeechScope["SpeechRecognition"]>>;

/** A browser's recognition that a test drives by hand. */
const recognitionScope = () => {
  const made: Recognition[] = [];
  class FakeRecognition implements Recognition {
    lang = "";
    continuous = false;
    interimResults = false;
    onresult: Recognition["onresult"] = null;
    onerror: Recognition["onerror"] = null;
    onend: Recognition["onend"] = null;
    readonly start = vi.fn();
    readonly stop = vi.fn(() => this.onend?.());
    readonly abort = vi.fn(() => this.onend?.());
    constructor() {
      made.push(this);
    }
  }
  const results = (resultIndex: number, heard: readonly (readonly [string, boolean])[]) =>
    ({ resultIndex, results: heard.map(([transcript, isFinal]) => Object.assign([{ transcript }], { isFinal })) }) as unknown as SpeechRecognitionEvent;
  return { scope: { webkitSpeechRecognition: FakeRecognition } satisfies SpeechScope, made, results };
};

describe("the browser's speech engine", () => {
  it("has no part a browser lacks", () => {
    const engine = browserEngine({});
    expect(engine.recognizer).toBeNull();
    expect(engine.synthesizer).toBeNull();
  });

  it("hands over each settled stretch of words once, and the unsettled ones as they change", () => {
    const { scope, made, results } = recognitionScope();
    const words: string[] = [];
    const hearing: string[] = [];
    const ends: (ListenProblem | null)[] = [];
    const listening = browserEngine(scope).recognizer?.listen({ language: "ar-SA", onWords: (heard) => words.push(heard), onHearing: (heard) => hearing.push(heard), onEnd: (problem) => ends.push(problem) });
    const [recognition] = made;
    if (recognition === undefined || listening === undefined) throw new Error("no recognition was started");
    expect(recognition.lang).toBe("ar-SA");
    expect(recognition.start).toHaveBeenCalledOnce();
    recognition.onresult?.(results(0, [["open the", false]]));
    recognition.onresult?.(results(0, [[" Open the decisions ", true]]));
    recognition.onresult?.(results(0, [["Open the decisions", true], ["for to", false]]));
    recognition.onresult?.(results(1, [["Open the decisions", true], ["for tonight", true]]));
    listening.finish();
    expect(words).toEqual(["Open the decisions", "for tonight"]);
    expect(hearing).toEqual(["open the", "", "for to", "", ""]);
    expect(ends).toEqual([null]);
  });

  it("names a blocked microphone as the problem, and a silence as none", () => {
    const { scope, made } = recognitionScope();
    const ends: (ListenProblem | null)[] = [];
    const request = { language: "en", onWords: () => undefined, onHearing: () => undefined, onEnd: (problem: ListenProblem | null) => ends.push(problem) };
    const recognizer = browserEngine(scope).recognizer;
    recognizer?.listen(request);
    made[0]?.onerror?.({ error: "not-allowed" } as SpeechRecognitionErrorEvent);
    made[0]?.onend?.();
    recognizer?.listen(request);
    made[1]?.onerror?.({ error: "no-speech" } as SpeechRecognitionErrorEvent);
    made[1]?.onend?.();
    expect(ends).toEqual([LISTEN_PROBLEMS.blocked, null]);
  });

  it("speaks a text sentence by sentence in the asked voice, and is silent once cancelled", () => {
    const voice = { voiceURI: "urn:majed", name: "Majed", lang: "ar_SA", localService: false } as SpeechSynthesisVoice;
    const queued: SpeechSynthesisUtterance[] = [];
    const synthesis = {
      getVoices: () => [voice],
      speak: (utterance: SpeechSynthesisUtterance) => { queued.push(utterance); },
      cancel: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    };
    class FakeUtterance {
      lang = "";
      voice: SpeechSynthesisVoice | null = null;
      onend: (() => void) | null = null;
      onerror: (() => void) | null = null;
      constructor(readonly text: string) {}
    }
    const engine = browserEngine({ speechSynthesis: synthesis as unknown as SpeechSynthesis, SpeechSynthesisUtterance: FakeUtterance as unknown as typeof SpeechSynthesisUtterance });
    expect(engine.synthesizer?.voices()).toEqual([{ id: "urn:majed", name: "Majed", language: "ar-SA", onDevice: false }]);
    const ended = vi.fn();
    engine.synthesizer?.speak({ text: "Two shifts ended. One is still going.", language: "en", voiceId: "urn:majed", onEnd: ended });
    expect(queued.map((utterance) => utterance.text)).toEqual(["Two shifts ended."]);
    expect(queued[0]).toMatchObject({ lang: "en", voice });
    queued[0]?.onend?.(new Event("end") as SpeechSynthesisEvent);
    expect(queued.map((utterance) => utterance.text)).toEqual(["Two shifts ended.", "One is still going."]);
    queued[1]?.onend?.(new Event("end") as SpeechSynthesisEvent);
    expect(ended).toHaveBeenCalledExactlyOnceWith(null);

    const cancelledEnd = vi.fn();
    const speaking = engine.synthesizer?.speak({ text: "First. Second.", language: "en", voiceId: null, onEnd: cancelledEnd });
    speaking?.cancel();
    queued[2]?.onend?.(new Event("end") as SpeechSynthesisEvent);
    expect(queued).toHaveLength(3);
    expect(cancelledEnd).not.toHaveBeenCalled();
  });
});
