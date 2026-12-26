import type { Block } from "@shared/markdown/parse";
import type { EvidenceFile, EvidencePair, EvidenceParts } from "./receipt-parts";
import { evidenceParts } from "./receipt-parts";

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

/** Which side of a pair is showing. */
export const PAIR_SIDES = { before: "before", after: "after" } as const;
export type PairSide = (typeof PAIR_SIDES)[keyof typeof PAIR_SIDES];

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
export const entriesOfParts = (parts: EvidenceParts, place: EvidencePlace): EvidenceEntry[] => [
  ...parts.pairs.map((pair) => pairOf(pair, place)),
  ...parts.images.map((file) => pictureOf(file, place)),
  ...parts.clips.map((file) => clipOf(file, place)),
];

/** The viewable evidence of one receipt's evidence section. */
export const entriesOfBlocks = (blocks: readonly Block[], place: EvidencePlace): EvidenceEntry[] => entriesOfParts(evidenceParts(blocks), place);

/** Where a file sits in the list; -1 when the list does not hold it. */
export const indexOfPath = (entries: readonly EvidenceEntry[], path: string): number =>
  entries.findIndex((entry) => (entry.kind === EVIDENCE_VIEWS.pair ? entry.before.path === path || entry.after.path === path : entry.file.path === path));

/** Which side of a pair a path names; before for any other file. */
export const sideOfPath = (entry: EvidenceEntry, path: string): PairSide =>
  entry.kind === EVIDENCE_VIEWS.pair && entry.after.path === path ? PAIR_SIDES.after : PAIR_SIDES.before;

/** The file a step is showing: the chosen side of a pair, or the picture or clip itself. */
export const fileOf = (entry: EvidenceEntry, side: PairSide): EvidenceFile => {
  if (entry.kind !== EVIDENCE_VIEWS.pair) return entry.file;
  return side === PAIR_SIDES.after ? entry.after : entry.before;
};

/** The name a person reads for a step: the pair's two names, or the file's own. */
export const nameOf = (entry: EvidenceEntry, before: string, after: string): string => {
  if (entry.kind === EVIDENCE_VIEWS.pair) {
    const left = entry.before.label === "" ? before : entry.before.label;
    const right = entry.after.label === "" ? after : entry.after.label;
    return `${left} · ${right}`;
  }
  return entry.file.label === "" ? entry.file.path : entry.file.label;
};

/** The name of the file a step is showing, for a pair the side on screen. */
export const shownNameOf = (entry: EvidenceEntry, side: PairSide, before: string, after: string): string => {
  if (entry.kind !== EVIDENCE_VIEWS.pair) return nameOf(entry, before, after);
  const file = fileOf(entry, side);
  if (file.label !== "") return file.label;
  return side === PAIR_SIDES.after ? after : before;
};
