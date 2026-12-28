import type { Block } from "@shared/markdown/parse";
import type { EvidenceFile, EvidencePair, SortedEvidence } from "./receipt-parts";
import { evidenceParts, formOf } from "./receipt-parts";

/** What one step of the evidence viewer shows. */
export const EVIDENCE_VIEWS = { picture: "picture", pair: "pair", clip: "clip" } as const;
export type EvidenceView = (typeof EVIDENCE_VIEWS)[keyof typeof EVIDENCE_VIEWS];

/** Which receipt an entry belongs to, and the item that receipt is for. */
export interface EvidencePlace {
  readonly item: string;
  readonly receiptId: string;
}

interface EvidenceEntryBase extends EvidencePlace {
  readonly key: string;
}

/** One picture of a receipt. */
export interface PictureEntry extends EvidenceEntryBase {
  readonly kind: typeof EVIDENCE_VIEWS.picture;
  readonly file: EvidenceFile;
}

/** A before-and-after pair, shown as one step. */
export interface PairEntry extends EvidenceEntryBase {
  readonly kind: typeof EVIDENCE_VIEWS.pair;
  readonly before: EvidenceFile;
  readonly after: EvidenceFile;
}

/** One clip of a receipt. */
export interface ClipEntry extends EvidenceEntryBase {
  readonly kind: typeof EVIDENCE_VIEWS.clip;
  readonly file: EvidenceFile;
}

export type EvidenceEntry = PictureEntry | PairEntry | ClipEntry;

const keyOf = (receiptId: string, path: string): string => `${receiptId}:${path}`;

const pictureOf = (file: EvidenceFile, place: EvidencePlace): PictureEntry => ({
  kind: EVIDENCE_VIEWS.picture,
  key: keyOf(place.receiptId, file.path),
  item: place.item,
  receiptId: place.receiptId,
  file,
});

const pairOf = (pair: EvidencePair, place: EvidencePlace): PairEntry => ({
  kind: EVIDENCE_VIEWS.pair,
  key: keyOf(place.receiptId, pair.before.path),
  item: place.item,
  receiptId: place.receiptId,
  before: pair.before,
  after: pair.after,
});

const clipOf = (file: EvidenceFile, place: EvidencePlace): ClipEntry => ({
  kind: EVIDENCE_VIEWS.clip,
  key: keyOf(place.receiptId, file.path),
  item: place.item,
  receiptId: place.receiptId,
  file,
});

/** The viewable evidence of one receipt, in the order the receipt draws it: pairs, then other pictures, then clips. */
export const entriesOfParts = (parts: SortedEvidence, place: EvidencePlace): EvidenceEntry[] => [
  ...parts.pairs.map((pair) => pairOf(pair, place)),
  ...parts.images.map((file) => pictureOf(file, place)),
  ...parts.clips.map((file) => clipOf(file, place)),
];

/** The viewable evidence of one receipt's evidence section. */
export const entriesOfBlocks = (blocks: readonly Block[], place: EvidencePlace): EvidenceEntry[] => entriesOfParts(evidenceParts(blocks), place);

/** Where a file sits in the list; -1 when the list does not hold it. */
export const indexOfPath = (entries: readonly EvidenceEntry[], path: string): number =>
  entries.findIndex((entry) => (entry.kind === EVIDENCE_VIEWS.pair ? entry.before.path === path || entry.after.path === path : entry.file.path === path));

/** The files a step shows together: a pair's before and after, in that order, or the one picture or clip. */
export const filesOf = (entry: EvidenceEntry): readonly [EvidenceFile, ...EvidenceFile[]] =>
  entry.kind === EVIDENCE_VIEWS.pair ? [entry.before, entry.after] : [entry.file];

/** The number a file name opens with to keep its place in the folder. */
const PLACE_MARK = /^\d{1,2}[-_.\s]+/;
const SIDE_WORD = /\b(?:before|after)\b/gi;
/** The side a caption opens with, with what parts it from the rest, and the side it ends with. */
const SIDE_AT_THE_START = /^(?:before|after)\b[\s:,–—-]*/i;
const SIDE_AT_THE_END = /\b(?:before|after)\)?$/i;
/** What may part a caption's last side from the words before it, and the words of a file name from each other. */
const CAPTION_MARK = /[\s:,(–—-]/;
const NAME_MARK = /[-_.\s]/;

/** A text without the marks it ends with. */
const withoutMarksAtTheEnd = (text: string, mark: RegExp): string => {
  let end = text.length;
  while (end > 0 && mark.test(text.charAt(end - 1))) end -= 1;
  return text.slice(0, end);
};

/** A caption without the side it opens or ends with. */
const withoutSideAtAnEnd = (caption: string): string => {
  const opened = caption.replace(SIDE_AT_THE_START, "");
  const closed = opened.replace(SIDE_AT_THE_END, "");
  return closed === opened ? opened : withoutMarksAtTheEnd(closed, CAPTION_MARK);
};

/** A file name as words: `19-answer-buttons.png` as `Answer buttons`. */
const wordsOfFile = (path: string): string => {
  const name = path.slice(path.lastIndexOf("/") + 1).replace(/\.[^.]+$/, "");
  const words = name.replace(PLACE_MARK, "").replaceAll(/[-_\s]+/g, " ").trim() || name;
  return `${words.charAt(0).toUpperCase()}${words.slice(1)}`;
};

/** Whether a label only repeats a file's name. */
const isFileName = (label: string): boolean => label === "" || (!label.includes(" ") && formOf(label) !== "file");

/** What a person reads for one file: the caption it was given, or its file name as words. */
export const fileTitle = ({ label, path }: EvidenceFile): string => (isFileName(label) ? wordsOfFile(label || path) : label);

/** What a before and after both show, without the side; empty when their names say nothing more than the side. */
export const pairTitle = ({ before }: EvidencePair): string => {
  const caption = isFileName(before.label) ? "" : withoutSideAtAnEnd(before.label).trim();
  // A caption with the side inside its sentence does not read without it, so the file name speaks.
  if (caption !== "" && caption.search(SIDE_WORD) < 0) return caption;
  const sideless = before.path.slice(before.path.lastIndexOf("/") + 1).replace(/\.[^.]+$/, "").replaceAll(SIDE_WORD, "");
  const name = withoutMarksAtTheEnd(sideless, NAME_MARK).replace(/^[-_.\s]+/, "");
  return name === "" ? "" : wordsOfFile(`${name}.png`);
};

/** The name a person reads for a step: what a pair shows, or the file's own. */
export const nameOf = (entry: EvidenceEntry, before: string, after: string): string => {
  if (entry.kind === EVIDENCE_VIEWS.pair) {
    const title = pairTitle(entry);
    return title === "" ? `${before} · ${after}` : title;
  }
  return fileTitle(entry.file);
};
