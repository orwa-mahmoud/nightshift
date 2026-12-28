import type { CheckResult, CriterionAnswer, TokenCount } from "@contracts/shifts";
import { CHECK_RESULTS, CRITERION_ANSWERS, RECEIPT_CLIP_TYPES, RECEIPT_IMAGE_TYPES } from "@contracts/shifts";
import type { Block, Inline, ListItem, RecordSection } from "@shared/markdown/parse";
import { lineRest, parseBlocks, plainText, recordParts, sectionKey } from "@shared/markdown/parse";

/** One working session an item's receipt records. */
export interface ReceiptSession {
  readonly id: string;
  /** Epoch seconds. */
  readonly start: number;
  readonly end: number;
  readonly workingSeconds: number;
  readonly pausedSeconds: number;
  readonly pauseReason: string | null;
  readonly host: string | null;
  /** The connection of the host it ran on; null when the line names none. */
  readonly connection: string | null;
  readonly model: string | null;
  /** How the session ended, as the record says: ticked, usage limit, stopped. */
  readonly ended: string;
}

/** A receipt taken apart for its view. */
export interface ReceiptParts {
  /** The item's number as its title writes it; null for a title without one. */
  readonly number: string | null;
  readonly title: string;
  readonly tokens: TokenCount | null;
  readonly sessions: readonly ReceiptSession[];
  /** The item its work is counted with, when the records cannot tell the two apart. */
  readonly countedWith: string | null;
  /** What the receipt says before its first section. */
  readonly lead: readonly Block[];
  readonly sections: readonly RecordSection[];
  /** What the receipt's own text holds of the commands that ran: the link to their page, or the list an earlier version wrote; null when it holds neither. */
  readonly ran: readonly Block[] | null;
  /** Where the item's time went, as the runtime wrote it under the receipt. */
  readonly timeStates: readonly Block[];
}

// The mark of a block opens a line: a command the receipt lists may name one inside its own.
const USAGE_BLOCK = /^<!-- usage -->[\s\S]*?^<!-- \/usage -->/m;
/** The commands the runtime observed, which the view draws from their records and not from this text. A receipt may hold copies of the block, and one may lack its first mark. */
const COMMANDS_BLOCK = /^(?:<!-- commands -->\n)?((?:## What ran\n|\*\*What ran:\*\*)[\s\S]*?)^<!-- \/commands -->/gm;
/** What is left of a copy that was cut inside one of its rows: from the rest of that row to the end mark. */
const CUT_COMMANDS = /^(?!\||#|<!--).*\|\n(?:(?!#|<!--).*\n)*<!-- \/commands -->/gm;
const NAV_BLOCK = /^<!-- nightshift:nav -->[\s\S]*?^<!-- \/nightshift:nav -->/m;
const TIME_STATES_BLOCK = /^<!-- nightshift:time-states -->([\s\S]*?)^<!-- \/nightshift:time-states -->/m;
const TOKENS = /<!-- tokens (\d+) (\d+) (\d+) (\d+) (\d+) -->/;
const SESSION_DATA = /<!-- session-data\n([\s\S]*?)-->/;
const COUNTED_WITH = / counted=(\S+)/;
/** The number a title opens with: digits, a dot and a space. */
const NUMBER_MARK = /^(\d+)\.\s/;
/** The fields a session line carries before its `key=value` extras. */
const SESSION_FIELDS = 7;

/** A title that opens with its item's number: the number, and the words after it; null for any other title. */
const numberedTitle = (title: string): { readonly number: string; readonly title: string } | null => {
  const mark = NUMBER_MARK.exec(title);
  if (mark?.[1] === undefined) return null;
  const words = lineRest(title.slice(mark[0].length));
  return words === null ? null : { number: mark[1], title: words };
};

const sessionOf = (line: string): ReceiptSession | null => {
  const fields = line.trim().split(/\s+/);
  if (fields.length < SESSION_FIELDS) return null;
  const [id = "", start, end, working, , , ended = ""] = fields;
  const extras = new Map(fields.slice(SESSION_FIELDS).map((field) => {
    const at = field.indexOf("=");
    return [field.slice(0, at), field.slice(at + 1)] as const;
  }));
  const numbers = [start, end, working].map(Number);
  if (numbers.some((value) => !Number.isFinite(value))) return null;
  const [host = null, ...model] = (extras.get("host") ?? "").split("/");
  const why = extras.get("why");
  return {
    id,
    start: numbers[0] ?? 0,
    end: numbers[1] ?? 0,
    workingSeconds: numbers[2] ?? 0,
    pausedSeconds: Number(extras.get("paused") ?? 0) || 0,
    pauseReason: why === undefined ? null : decodeURIComponent(why),
    host: host === "" ? null : host,
    connection: extras.get("connection") ?? null,
    model: model.length === 0 ? null : model.join("/"),
    ended: decodeURIComponent(ended),
  };
};

/** A receipt's Markdown as its parts: the usage its header shows, its sessions, and its sections. */
export const receiptParts = (markdown: string): ReceiptParts => {
  const usage = USAGE_BLOCK.exec(markdown)?.[0] ?? "";
  const tokens = TOKENS.exec(usage);
  const lines = SESSION_DATA.exec(usage)?.[1] ?? "";
  const counted = COUNTED_WITH.exec(lines)?.[1];
  const sessions = lines
    .split("\n")
    .map(sessionOf)
    .filter((session) => session !== null);
  const ran = [...markdown.matchAll(COMMANDS_BLOCK)].at(-1)?.[1];
  const ranParts = ran === undefined ? null : recordParts(ran);
  const parts = recordParts(markdown.replace(USAGE_BLOCK, "").replace(NAV_BLOCK, "").replace(COMMANDS_BLOCK, "").replace(CUT_COMMANDS, "").replace(TIME_STATES_BLOCK, ""));
  const numbered = numberedTitle(parts.title ?? "");
  return {
    number: numbered?.number ?? null,
    title: numbered?.title ?? parts.title ?? "",
    tokens: tokens === null ? null : { input: Number(tokens[1]), cacheWrite: Number(tokens[2]), cacheRead: Number(tokens[3]), output: Number(tokens[4]), reasoning: Number(tokens[5]) },
    sessions,
    countedWith: counted === undefined ? null : decodeURIComponent(counted),
    lead: parts.lead,
    sections: parts.sections,
    ran: ranParts && (ranParts.sections[0]?.blocks ?? ranParts.lead),
    timeStates: parseBlocks(TIME_STATES_BLOCK.exec(markdown)?.[1] ?? ""),
  };
};

/** The sections the shipped receipt template names, by the key of their heading. */
export const RECEIPT_SECTIONS = {
  criteria: "done criteria",
  delivered: "what was delivered",
  approach: "why",
  rejected: "tried and rejected",
  checks: "verification",
  database: "database changes",
  notVerified: "not verified",
  evidence: "evidence",
  steps: "check it yourself",
  outputs: "outputs",
  parked: "parked decisions and snags",
} as const;

export type ReceiptSectionKind = keyof typeof RECEIPT_SECTIONS;

/** The section where a receipt answers what its item promised. */
export const criteriaSection = (sections: readonly RecordSection[]): RecordSection | undefined => sections.find((section) => sectionKey(section.heading) === RECEIPT_SECTIONS.criteria);

const NONE = /^none\.?$/i;

/** Whether a section says only that there is nothing to say, as `None.` or `- None.`. */
export const saysNone = (blocks: readonly Block[]): boolean => {
  const [block] = blocks;
  if (block === undefined) return true;
  if (blocks.length > 1) return false;
  if (block.kind === "paragraph") return NONE.test(plainText(block.inline).trim());
  const [item] = block.kind === "list" ? block.items : [];
  return block.kind === "list" && block.items.length === 1 && item?.children.length === 0 && NONE.test(plainText(item.inline).trim());
};

/** One check as the receipt's verification section writes it. */
interface StatedCheck {
  /** The command the line names in code; null for a line that names none. */
  readonly command: string | null;
  readonly said: readonly Inline[];
  /** The result the line states right beside its command; null when it states none the app knows. */
  readonly stated: CheckResult | null;
  /** The time the line gives, as written. */
  readonly duration: string | null;
  /** What the receipt keeps under the line: its output. */
  readonly output: readonly Block[];
}

const STATED: readonly (readonly [RegExp, CheckResult])[] = [
  [/^(?:not run|not verified|did not run|never ran)\b/i, CHECK_RESULTS.notVerified],
  [/^(?:✓|✅|passed|pass|green|ok)(?:\b|$)/i, CHECK_RESULTS.passed],
  [/^(?:✗|❌|failed|fail|red)(?:\b|$)/i, CHECK_RESULTS.failed],
  [/^skipped\b/i, CHECK_RESULTS.skipped],
  [/^unavailable\b/i, CHECK_RESULTS.unavailable],
  [/^pending\b/i, CHECK_RESULTS.pending],
];
const SEPARATORS = /^[\s—–\-:·→=>,(]+/;
/** A time a check took, such as `40s` or `2.5 min`. */
const DURATION = /\b\d+(?:\.\d+)?\s?(?:ms|s|sec|seconds?|m|min|minutes?|h)\b/i;
/** The seconds or minutes that may follow it, as in `1m 20s`. */
const DURATION_REST = /\s\d+(?:\.\d+)?\s?[sm]\b/iy;

/** The first time a check took that some words name, with the seconds or minutes after it; null when they name none. */
const durationOf = (words: string): string | null => {
  const first = DURATION.exec(words);
  if (first === null) return null;
  DURATION_REST.lastIndex = first.index + first[0].length;
  return `${first[0]}${DURATION_REST.exec(words)?.[0] ?? ""}`;
};

const statedOf = (words: string): CheckResult | null => {
  const text = words.replace(SEPARATORS, "");
  return STATED.find(([pattern]) => pattern.test(text))?.[1] ?? null;
};

const checkOf = (item: ListItem): StatedCheck => {
  const at = item.inline.findIndex((run) => run.kind === "code");
  const code = item.inline[at];
  const after = plainText(item.inline.slice(at + 1));
  const before = plainText(item.inline.slice(0, Math.max(at, 0)));
  return {
    command: code?.kind === "code" ? code.text : null,
    said: item.inline,
    stated: statedOf(after) ?? statedOf(before),
    duration: durationOf(after),
    output: item.children,
  };
};

/** The checks a verification section lists, and whatever else it says. */
export const statedChecks = (blocks: readonly Block[]): { readonly checks: readonly StatedCheck[]; readonly notes: readonly Block[] } => ({
  checks: blocks.flatMap((block) => (block.kind === "list" ? block.items.map(checkOf) : [])),
  notes: blocks.filter((block) => block.kind !== "list"),
});

/** What a file a receipt names as evidence is. */
const EVIDENCE_FORMS = { image: "image", clip: "clip", file: "file" } as const;
type EvidenceForm = (typeof EVIDENCE_FORMS)[keyof typeof EVIDENCE_FORMS];

export interface EvidenceFile {
  readonly form: EvidenceForm;
  readonly label: string;
  /** As the receipt writes it, relative to the receipt. */
  readonly path: string;
}

/** Two pictures of one thing, taken before and after the change. */
export interface EvidencePair {
  readonly before: EvidenceFile;
  readonly after: EvidenceFile;
}

/** One measured figure before and after the change. */
export interface Measure {
  readonly name: string;
  readonly before: string;
  readonly after: string;
  /** The change as a share of the earlier figure; null when either is not a number, the two are in different units, or the earlier is zero. */
  readonly change: number | null;
}

/** A receipt's evidence by its kind. */
export interface EvidenceParts {
  readonly pairs: readonly EvidencePair[];
  readonly images: readonly EvidenceFile[];
  readonly clips: readonly EvidenceFile[];
  readonly files: readonly EvidenceFile[];
  readonly measures: readonly Measure[];
  /** Evidence the item asked for that could not be produced, each as written. */
  readonly unavailable: readonly (readonly Inline[])[];
  /** Everything else the section says. */
  readonly rest: readonly Block[];
}

const WEB_ADDRESS = /^[a-z][a-z0-9+.-]*:/i;
const BEFORE = /\bbefore\b/i;
const AFTER = /\bafter\b/i;
const BEFORE_OR_AFTER = /\b(?:before|after)\b/gi;
/** Evidence that could not be produced is written `unavailable — <reason>`. */
const UNAVAILABLE = /\bunavailable\s*[—–:-]/i;
/** A figure and the word or the sign after it. */
const FIGURE = /(-?\d+(?:,\d{3})*(?:[.,]\d+)?)\s*(%|\p{L}+)?/u;
/** A figure whose commas part its thousands; in any other a comma is the decimal one. */
const IN_THOUSANDS = /^-?[1-9]\d{0,2}(?:,\d{3})+(?:\.\d+)?$/;
/** The units of time, size and share a measure is written in: a figure in one says nothing against a figure in another. */
const UNITS = new Set(["ms", "s", "sec", "min", "m", "h", "b", "kb", "mb", "gb", "kib", "mib", "gib", "%"]);

const extensionOf = (path: string): string => path.slice(path.lastIndexOf(".") + 1).toLowerCase();

/** What a file is, by its name. */
export const formOf = (path: string): EvidenceForm => {
  const extension = extensionOf(path);
  if (Object.hasOwn(RECEIPT_IMAGE_TYPES, extension)) return EVIDENCE_FORMS.image;
  return Object.hasOwn(RECEIPT_CLIP_TYPES, extension) ? EVIDENCE_FORMS.clip : EVIDENCE_FORMS.file;
};

/** A path a receipt writes as it sits in the receipts folder: `./folder/a.png` as `folder/a.png`. */
export const receiptRelative = (path: string): string => path.replace(/^\.\//, "");

const filesIn = (inline: readonly Inline[]): EvidenceFile[] =>
  inline.flatMap((run): EvidenceFile[] => {
    if (run.kind === "image") return WEB_ADDRESS.test(run.src) ? [] : [{ form: EVIDENCE_FORMS.image, label: run.alt, path: receiptRelative(run.src) }];
    if (run.kind === "link") return WEB_ADDRESS.test(run.href) || run.href.startsWith("#") ? [] : [{ form: formOf(run.href), label: plainText(run.children), path: receiptRelative(run.href) }];
    return run.kind === "strong" || run.kind === "emphasis" ? filesIn(run.children) : [];
  });

const filesOf = (blocks: readonly Block[]): EvidenceFile[] =>
  blocks.flatMap((block): EvidenceFile[] => {
    switch (block.kind) {
      case "image":
        return WEB_ADDRESS.test(block.src) ? [] : [{ form: EVIDENCE_FORMS.image, label: block.alt, path: receiptRelative(block.src) }];
      case "paragraph":
      case "heading":
        return filesIn(block.inline);
      case "list":
        return block.items.flatMap((item) => [...filesIn(item.inline), ...filesOf(item.children)]);
      case "table":
        return block.rows.flatMap((row) => row.flatMap(filesIn));
      case "quote":
        return filesOf(block.blocks);
      default:
        return [];
    }
  });

/** What two pictures share once "before" and "after" are taken out of their names. */
const pairKey = (file: EvidenceFile): string => `${file.path} ${file.label}`.replaceAll(BEFORE_OR_AFTER, "").toLowerCase();

interface Figure {
  readonly value: number;
  /** The unit it is written in; null when it names none the app knows. */
  readonly unit: string | null;
}

const figureOf = (cell: string): Figure | null => {
  const [, number, word = ""] = FIGURE.exec(cell) ?? [];
  if (number === undefined) return null;
  const value = Number(IN_THOUSANDS.test(number) ? number.replaceAll(",", "") : number.replace(",", "."));
  const unit = word.toLowerCase();
  return Number.isFinite(value) ? { value, unit: UNITS.has(unit) ? unit : null } : null;
};

/** How much a figure moved, as a share of the earlier one; null when the two cannot be compared. */
const changeOf = (from: Figure | null, to: Figure | null): number | null => {
  if (from === null || to === null || from.value === 0) return null;
  if (from.unit !== null && to.unit !== null && from.unit !== to.unit) return null;
  return (to.value - from.value) / from.value;
};

const measuresOf = (block: Block): Measure[] | null => {
  if (block.kind !== "table") return null;
  const headings = block.header.map((cell) => plainText(cell));
  const before = headings.findIndex((heading) => BEFORE.test(heading));
  const after = headings.findIndex((heading) => AFTER.test(heading));
  if (before < 0 || after < 0) return null;
  const name = headings.findIndex((_, index) => index !== before && index !== after);
  return block.rows.map((row) => {
    const was = plainText(row[before] ?? []);
    const is = plainText(row[after] ?? []);
    return { name: plainText(row[name] ?? []), before: was, after: is, change: changeOf(figureOf(was), figureOf(is)) };
  });
};

/** Whether some words say a piece of evidence could not be produced. */
const saysUnavailable = (inline: readonly Inline[]): boolean => UNAVAILABLE.test(plainText(inline));

/**
 * What an evidence section says besides its files: the figures its tables measure, each line saying
 * evidence could not be produced, and the rest of its blocks. Its pictures are drawn from their files.
 */
const evidenceText = (blocks: readonly Block[]): Pick<EvidenceParts, "measures" | "unavailable" | "rest"> => {
  const unavailable: (readonly Inline[])[] = [];
  const measures: Measure[] = [];
  const rest: Block[] = [];
  for (const block of blocks) {
    const measured = measuresOf(block);
    if (measured !== null) measures.push(...measured);
    else if (block.kind === "paragraph" && saysUnavailable(block.inline)) unavailable.push(block.inline);
    else if (block.kind === "list") {
      unavailable.push(...block.items.filter((item) => saysUnavailable(item.inline)).map((item) => item.inline));
      const kept = block.items.filter((item) => !saysUnavailable(item.inline));
      if (kept.length > 0) rest.push({ ...block, items: kept });
    } else if (block.kind !== "image") rest.push(block);
  }
  return { measures, unavailable, rest };
};

/** A shift's evidence files by kind, its pictures paired before and after. */
export type SortedEvidence = Pick<EvidenceParts, "pairs" | "images" | "clips" | "files">;

/** Some evidence files by kind: pictures paired before and after, the other pictures, clips, and any other file. */
export const sortedEvidence = (files: readonly EvidenceFile[]): SortedEvidence => {
  const pictures = files.filter((file) => file.form === EVIDENCE_FORMS.image);
  const said = (file: EvidenceFile, word: RegExp) => word.test(file.path) || word.test(file.label);
  const pairs: EvidencePair[] = [];
  for (const before of pictures.filter((file) => said(file, BEFORE) && !said(file, AFTER))) {
    const after = pictures.find((file) => said(file, AFTER) && !said(file, BEFORE) && pairKey(file) === pairKey(before));
    if (after !== undefined) pairs.push({ before, after });
  }
  const paired = new Set(pairs.flatMap((pair) => [pair.before.path, pair.after.path]));
  return {
    pairs,
    images: pictures.filter((file) => !paired.has(file.path)),
    clips: files.filter((file) => file.form === EVIDENCE_FORMS.clip),
    files: files.filter((file) => file.form === EVIDENCE_FORMS.file),
  };
};

/** An evidence section by kind: its files sorted, measured figures, and what could not be produced. `kept` is what else is kept for it, whether or not the section names it. */
export const evidenceParts = (blocks: readonly Block[], kept: readonly EvidenceFile[] = []): EvidenceParts => {
  const files: EvidenceFile[] = [];
  for (const file of [...filesOf(blocks), ...kept]) if (!files.some(({ path }) => path === file.path)) files.push(file);
  return { ...sortedEvidence(files), ...evidenceText(blocks) };
};

const COMMIT = /^[0-9a-f]{7,40}$/;

/** Whether a piece of code a receipt writes is a commit's hash. */
export const isCommit = (text: string): boolean => COMMIT.test(text);

/** One done criterion with the receipt's answer to it. */
export interface AnsweredCriterion {
  readonly number: number;
  /** The criterion as the item wrote it; empty when the item's own text is not at hand. */
  readonly text: string;
  readonly answer: CriterionAnswer;
  /** The check or evidence the receipt gives for its answer. */
  readonly proof: readonly Inline[];
  /** What the receipt writes under that line. */
  readonly more: readonly Block[];
}

const ANSWER_WORDS = /^(met|not met|not checked)\b[\s:.—–-]*/i;
const ANSWERS_BY_WORD: ReadonlyMap<string, CriterionAnswer> = new Map([
  ["met", CRITERION_ANSWERS.met],
  ["not met", CRITERION_ANSWERS.notMet],
]);

/** An answer that is all its bold words say. */
const ONLY_ANSWER = /^(?:met|not met|not checked)[\s:.—–-]*$/i;

/** A line's runs, with an answer written in bold as plain words. */
const withPlainAnswer = (inline: readonly Inline[]): readonly Inline[] => {
  const [first, ...rest] = inline;
  const bold = first?.kind === "strong" ? plainText(first.children) : "";
  return ONLY_ANSWER.test(bold) ? [{ kind: "text", text: bold }, ...rest] : inline;
};

const answerOf = ({ inline: written, children: more }: ListItem): Pick<AnsweredCriterion, "answer" | "proof" | "more"> => {
  const inline = withPlainAnswer(written);
  const first = inline[0];
  const said = first?.kind === "text" ? ANSWER_WORDS.exec(first.text) : null;
  if (first?.kind !== "text" || said === null) return { answer: CRITERION_ANSWERS.notChecked, proof: inline, more };
  const rest = first.text.slice(said[0].length);
  const proof = [...(rest === "" ? [] : [{ ...first, text: rest }]), ...inline.slice(1)];
  const answer = ANSWERS_BY_WORD.get((said[1] ?? "").toLowerCase()) ?? CRITERION_ANSWERS.notChecked;
  // "Met" with nothing to show for it is a claim, not an answer.
  const proven = plainText(proof).trim() !== "" || more.length > 0;
  return { answer: answer === CRITERION_ANSWERS.met && !proven ? CRITERION_ANSWERS.notChecked : answer, proof, more };
};

/**
 * An item's done criteria, each with the receipt's answer: the criteria in the order the item
 * wrote them, the answers in the order the receipt's Done criteria section lists them. A
 * criterion the receipt does not answer is not checked. When the item's own criteria are not at
 * hand, the answers stand alone under their numbers.
 */
export const answeredCriteria = (promised: readonly string[], blocks: readonly Block[]): AnsweredCriterion[] => {
  const answers = blocks.flatMap((block) => (block.kind === "list" ? block.items.map(answerOf) : []));
  const count = promised.length > 0 ? promised.length : answers.length;
  return Array.from({ length: count }, (_, index) => ({
    number: index + 1,
    text: promised[index] ?? "",
    answer: answers[index]?.answer ?? CRITERION_ANSWERS.notChecked,
    proof: answers[index]?.proof ?? [],
    more: answers[index]?.more ?? [],
  }));
};

/** The receipt's evidence section; undefined when it has none, or one that says none. */
export const evidenceSection = (sections: readonly RecordSection[]): RecordSection | undefined => sections.find((section) => sectionKey(section.heading) === RECEIPT_SECTIONS.evidence && !saysNone(section.blocks));
