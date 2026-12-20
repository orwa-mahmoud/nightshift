import { RECORD_KINDS, REVIEW_STEPS, type CompetitionHappening, type ReviewRecord, type TimelineEvent, type TimelineRecord } from "@contracts/timeline";
import type { ShiftBreak } from "./replay";

/** The steps of a review that no moment of the shift tells: an agent that came or went is one already. */
const REVIEW_WORDS = {
  [REVIEW_STEPS.findings]: "findings",
  [REVIEW_STEPS.changesRequested]: "changesRequested",
  [REVIEW_STEPS.approved]: "approved",
  [REVIEW_STEPS.integrated]: "integrated",
  [REVIEW_STEPS.checkFailed]: "checkFailed",
  [REVIEW_STEPS.mergeFailed]: "mergeFailed",
} as const satisfies Partial<Record<ReviewRecord["step"], string>>;
const isTold = (step: ReviewRecord["step"]): step is keyof typeof REVIEW_WORDS => step in REVIEW_WORDS;

/** The steps of a competition worth a line of their own. A count tells no more than the votes before it and the result after it. */
const COMPETITION_WORDS = { presented: "presented", revised: "revised", withdrawn: "withdrawn", withoutJudge: "withoutJudge", ballot: "ballot", recommended: "recommended", verdict: "verdict" } as const satisfies Partial<Record<CompetitionHappening["kind"], string>>;
const isSaid = (kind: CompetitionHappening["kind"]): kind is keyof typeof COMPETITION_WORDS => kind in COMPETITION_WORDS;

export type StepWord = (typeof REVIEW_WORDS)[keyof typeof REVIEW_WORDS] | "seriousFindings" | (typeof COMPETITION_WORDS)[keyof typeof COMPETITION_WORDS];

interface Told {
  readonly id: string;
  readonly at: string;
}
/** One line of the story of a shift: a moment, a step of a review or a competition, or the beginning or the end of a pause. */
export type StoryLine = Told &
  (
    | { readonly kind: "moment"; readonly event: TimelineEvent }
    | { readonly kind: "step"; readonly word: StepWord; readonly itemId: string | null; readonly who: Pick<TimelineEvent, "role" | "number"> | null }
    | { readonly kind: "paused"; readonly pause: ShiftBreak }
    | { readonly kind: "resumed" }
  );

/** A candidate by the Builder that makes it, a Judge by its number. */
const whoIn = (step: CompetitionHappening): Pick<TimelineEvent, "role" | "number"> | null => {
  switch (step.kind) {
    case "presented":
    case "revised":
    case "withdrawn":
      return { role: "builder", number: step.candidate };
    case "ballot":
      return { role: "judge", number: step.ballot.judge };
    case "withoutJudge":
      return { role: "judge", number: step.judge };
    default:
      return null;
  }
};

const stepOf = (record: TimelineRecord): readonly StoryLine[] => {
  const { id, at, itemId } = record;
  if (record.kind === RECORD_KINDS.review) {
    if (!isTold(record.step)) return [];
    const word = record.step === REVIEW_STEPS.findings && record.serious === true ? "seriousFindings" : REVIEW_WORDS[record.step];
    return [{ kind: "step", id, at, itemId, word, who: null }];
  }
  if (record.kind !== RECORD_KINDS.competitionStep || !isSaid(record.step.kind)) return [];
  return [{ kind: "step", id, at, itemId, word: COMPETITION_WORDS[record.step.kind], who: whoIn(record.step) }];
};

const breakOf = (pause: ShiftBreak): readonly StoryLine[] => {
  const line = (time: number, kind: "paused" | "resumed"): Told => ({ id: `${kind}:${String(time)}`, at: new Date(time).toISOString() });
  return [{ ...line(pause.from, "paused"), kind: "paused", pause }, ...(pause.to === null ? [] : [{ ...line(pause.to, "resumed"), kind: "resumed" } as const])];
};

/** Everything the floor acts out, in words and in order, each thing told once. */
export const storyOf = (events: readonly TimelineEvent[], records: readonly TimelineRecord[], pauses: readonly ShiftBreak[]): readonly StoryLine[] => {
  const lines: readonly StoryLine[] = [...events.map((event) => ({ kind: "moment", id: event.id, at: event.at, event }) as const), ...records.flatMap(stepOf), ...pauses.flatMap(breakOf)];
  const once = new Map(lines.filter(({ at }) => !Number.isNaN(Date.parse(at))).map((line) => [line.id, line]));
  return [...once.values()].sort((left, right) => Date.parse(left.at) - Date.parse(right.at));
};
