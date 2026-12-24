import type { SpeakProblem, Speaking, SpeechSynthesizer } from "./port";

/** One text to read aloud. */
export interface Reading {
  /** What the text is, so the screen can mark it while it is read; the same key is never queued twice. */
  readonly key: string;
  readonly text: string;
  readonly language: string;
  readonly voiceId: string | null;
}

export interface ReaderState {
  /** The text being read now. */
  readonly current: Reading | null;
  /** The texts waiting their turn, in order. */
  readonly waiting: readonly Reading[];
  /** Why the last reading ended early; cleared when the next one starts. */
  readonly problem: SpeakProblem | null;
}

/** A reader with nothing to read. */
export const IDLE: ReaderState = { current: null, waiting: [], problem: null };

/** How long a reading goes on with nothing on the page to stop it from: a conversation moved from the panel to its page needs a moment to show. */
const UNSEEN_MS = 2_000;

/**
 * Reads texts aloud one at a time for a whole window: one being read, the rest in a line behind
 * it. Every screen in the window reads and steers the same line, so two never speak at once.
 */
export class Reader {
  #state: ReaderState = IDLE;
  #speaking: Speaking | null = null;
  readonly #listeners = new Set<() => void>();
  /** How many controls that can stop the reading are on the page. */
  #controls = 0;

  constructor(private readonly synthesizer: SpeechSynthesizer) {}

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => { this.#listeners.delete(listener); };
  };

  /** Says that the controls of the reading are on the page, until the answered function is called. Once none is left, the reading stops. */
  readonly withControls = (): (() => void) => {
    this.#controls += 1;
    return () => {
      this.#controls -= 1;
      setTimeout(() => { if (this.#controls === 0) this.stop(); }, UNSEEN_MS);
    };
  };

  readonly state = (): ReaderState => this.#state;

  /** Reads this text now, in place of whatever was being read or waiting. */
  readNow(reading: Reading): void {
    this.#silence();
    this.#start(reading, []);
  }

  /** Reads this text after the ones already in line; a text already being read or waiting stays as it is. */
  readNext(reading: Reading): void {
    const { current, waiting } = this.#state;
    if (current?.key === reading.key || waiting.some((queued) => queued.key === reading.key)) return;
    if (current === null) this.#start(reading, []);
    else this.#set({ ...this.#state, waiting: [...waiting, reading] });
  }

  /** Leaves the text being read and goes on to the next one in line. */
  skip(): void {
    this.#silence();
    this.#advance(null);
  }

  /** Stops reading and empties the line. */
  stop(): void {
    this.#silence();
    this.#set(IDLE);
  }

  #silence(): void {
    this.#speaking?.cancel();
    this.#speaking = null;
  }

  #start(reading: Reading, waiting: readonly Reading[]): void {
    this.#set({ current: reading, waiting, problem: null });
    const speaking = this.synthesizer.speak({
      text: reading.text,
      language: reading.language,
      voiceId: reading.voiceId,
      onEnd: (problem) => {
        // An engine that ends synchronously has not handed back its handle yet; either way this reading is over.
        if (this.#state.current !== reading) return;
        this.#speaking = null;
        this.#advance(problem);
      },
    });
    if (this.#state.current === reading) this.#speaking = speaking;
  }

  /** A reading that failed stops the line: what stopped one text would stop the next. */
  #advance(problem: SpeakProblem | null): void {
    const [next, ...rest] = this.#state.waiting;
    if (problem !== null || next === undefined) this.#set({ current: null, waiting: [], problem });
    else this.#start(next, rest);
  }

  #set(state: ReaderState): void {
    this.#state = state;
    for (const listener of this.#listeners) listener();
  }
}
