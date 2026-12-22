import type { HealthFinding, HealthWords } from "@contracts/health";
import { worded, type Wording } from "@shared/api/worded";

/** Where the Health words keep Doctor's sentences: what it found, what to do, and the phrases inside either. */
const PLACES = { found: "doctor.found", advice: "doctor.advice", phrase: "doctor.phrase" } as const;

/** What words Doctor's sentences: the i18n instance, in the reader's language, and the namespace of the Health words. */
type DoctorWording = Omit<Wording, "phrases">;

const wordedAt = (wording: DoctorWording, place: typeof PLACES.found | typeof PLACES.advice, words: HealthWords): string | null => worded({ ...wording, phrases: PLACES.phrase }, place, words);

/** What Doctor found, in the reader's language, or in Doctor's own words when the app has none for it. */
export const foundText = (wording: DoctorWording, finding: HealthFinding): string => wordedAt(wording, PLACES.found, finding.words) ?? finding.text;

/** What to do about a finding, in the reader's language, or in Doctor's own words when the app has none for it; `null` when nothing is to be done. */
export const adviceText = (wording: DoctorWording, finding: HealthFinding): string | null => {
  if (finding.action === null) return null;
  return (finding.advice === null ? null : wordedAt(wording, PLACES.advice, finding.advice)) ?? finding.action;
};
