import type { CheckResult, CriterionAnswer, TokenCount } from "@contracts/runs";
import { CHECK_RESULTS, CRITERION_ANSWERS, RECEIPT_IMAGE_TYPES } from "@contracts/runs";
import type { Block, Inline, ListItem, RecordSection } from "@shared/markdown/parse";
import { plainText, recordParts } from "@shared/markdown/parse";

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
  /** What the receipt says before its first section. */
  readonly lead: readonly Block[];
  readonly sections: readonly RecordSection[];
  /** What the receipt's own text says ran, kept for a reader whose computer holds no record of the commands. */
  readonly ran: RecordSection | null;
}

const USAGE_BLOCK = /<!-- usage -->[\s\S]*?<!-- \/usage -->/;
/** The commands the runtime observed, which the view draws from their records and not from this text. */
const COMMANDS_BLOCK = /<!-- commands -->([\s\S]*?)<!-- \/commands -->/;
const NAV_BLOCK = /<!-- nightshift:nav -->[\s\S]*?<!-- \/nightshift:nav -->/;
const TOKENS = /<!-- tokens (\d+) (\d+) (\d+) (\d+) (\d+) -->/;
const SESSION_DATA = /<!-- session-data\n([\s\S]*?)-->/;
const NUMBERED = /^(\d+)\.\s+(.*)$/;
/** The fields a session line carries before its `key=value` extras. */
const SESSION_FIELDS = 7;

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
    model: model.length === 0 ? null : model.join("/"),
    ended: decodeURIComponent(ended),
  };
};

/** A receipt's Markdown as its parts: the usage its header shows, its sessions, and its sections. */
export const receiptParts = (markdown: string): ReceiptParts => {
  const usage = USAGE_BLOCK.exec(markdown)?.[0] ?? "";
  const tokens = TOKENS.exec(usage);
  const sessions = (SESSION_DATA.exec(usage)?.[1] ?? "")
    .split("\n")
    .map(sessionOf)
    .filter((session) => session !== null);
  const ran = COMMANDS_BLOCK.exec(markdown)?.[1] ?? "";
  const parts = recordParts(markdown.replace(USAGE_BLOCK, "").replace(NAV_BLOCK, "").replace(COMMANDS_BLOCK, ""));
  const numbered = NUMBERED.exec(parts.title ?? "");
  return {
    number: numbered?.[1] ?? null,
    title: numbered?.[2] ?? parts.title ?? "",
    tokens: tokens === null ? null : { input: Number(tokens[1]), cacheWrite: Number(tokens[2]), cacheRead: Number(tokens[3]), output: Number(tokens[4]), reasoning: Number(tokens[5]) },
    sessions,
    lead: parts.lead,
    sections: parts.sections,
    ran: recordParts(ran).sections[0] ?? null,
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

/** One check as the receipt's verification section writes it. */
export interface StatedCheck {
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
const DURATION = /\b\d+(?:\.\d+)?\s?(?:ms|s|sec|seconds?|m|min|minutes?|h)\b(?:\s\d+(?:\.\d+)?\s?(?:s|m)\b)?/i;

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
    duration: DURATION.exec(after)?.[0] ?? null,
    output: item.children,
  };
};

/** The checks a verification section lists, and whatever else it says. */
export const statedChecks = (blocks: readonly Block[]): { readonly checks: readonly StatedCheck[]; readonly notes: readonly Block[] } => ({
  checks: blocks.flatMap((block) => (block.kind === "list" ? block.items.map(checkOf) : [])),
  notes: blocks.filter((block) => block.kind !== "list"),
});

/** What a file a receipt names as evidence is. */
export const EVIDENCE_FORMS = { image: "image", clip: "clip", file: "file" } as const;
export type EvidenceForm = (typeof EVIDENCE_FORMS)[keyof typeof EVIDENCE_FORMS];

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
  /** The change as a share of the earlier figure; null when either is not a number or the earlier is zero. */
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

const CLIP_TYPES = new Set(["mp4", "webm", "mov", "m4v"]);
const WEB_ADDRESS = /^[a-z][a-z0-9+.-]*:/i;
const BEFORE = /\bbefore\b/i;
const AFTER = /\bafter\b/i;
const BEFORE_OR_AFTER = /\b(?:before|after)\b/gi;
/** Evidence that could not be produced is written `unavailable — <reason>`. */
const UNAVAILABLE = /\bunavailable\s*[—–:-]/i;
const NUMBER = /-?\d+(?:[.,]\d+)?/;

const extensionOf = (path: string): string => path.slice(path.lastIndexOf(".") + 1).toLowerCase();

const formOf = (path: string): EvidenceForm => {
  const extension = extensionOf(path);
  if (Object.hasOwn(RECEIPT_IMAGE_TYPES, extension)) return EVIDENCE_FORMS.image;
  return CLIP_TYPES.has(extension) ? EVIDENCE_FORMS.clip : EVIDENCE_FORMS.file;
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

const numberOf = (cell: string): number | null => {
  const found = NUMBER.exec(cell)?.[0];
  if (found === undefined) return null;
  const value = Number(found.replace(",", "."));
  return Number.isFinite(value) ? value : null;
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
    const [from, to] = [numberOf(was), numberOf(is)];
    return { name: plainText(row[name] ?? []), before: was, after: is, change: from === null || to === null || from === 0 ? null : (to - from) / from };
  });
};

/** An evidence section by kind: pictures paired before and after, clips, files, measured figures, and what could not be produced. */
export const evidenceParts = (blocks: readonly Block[]): EvidenceParts => {
  const all = filesOf(blocks);
  const files: EvidenceFile[] = [];
  for (const file of all) if (!files.some((kept) => kept.path === file.path)) files.push(file);
  const pictures = files.filter((file) => file.form === EVIDENCE_FORMS.image);
  const said = (file: EvidenceFile, word: RegExp) => word.test(file.path) || word.test(file.label);
  const pairs: EvidencePair[] = [];
  for (const before of pictures.filter((file) => said(file, BEFORE) && !said(file, AFTER))) {
    const after = pictures.find((file) => said(file, AFTER) && !said(file, BEFORE) && pairKey(file) === pairKey(before));
    if (after !== undefined) pairs.push({ before, after });
  }
  const paired = new Set(pairs.flatMap((pair) => [pair.before.path, pair.after.path]));
  const unavailable: (readonly Inline[])[] = [];
  const measures: Measure[] = [];
  const rest: Block[] = [];
  for (const block of blocks) {
    const measured = measuresOf(block);
    if (measured !== null) measures.push(...measured);
    else if (block.kind === "image") continue;
    else if (block.kind === "paragraph" && UNAVAILABLE.test(plainText(block.inline))) unavailable.push(block.inline);
    else if (block.kind === "list") {
      const kept = block.items.filter((item) => {
        const gone = UNAVAILABLE.test(plainText(item.inline));
        if (gone) unavailable.push(item.inline);
        return !gone;
      });
      if (kept.length > 0) rest.push({ ...block, items: kept });
    } else rest.push(block);
  }
  return {
    pairs,
    images: pictures.filter((file) => !paired.has(file.path)),
    clips: files.filter((file) => file.form === EVIDENCE_FORMS.clip),
    files: files.filter((file) => file.form === EVIDENCE_FORMS.file),
    measures,
    unavailable,
    rest,
  };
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
}

const ANSWER_WORDS = /^(met|not met|not checked)\b[\s:.—–-]*/i;

const answerOf = (inline: readonly Inline[]): { readonly answer: CriterionAnswer; readonly proof: readonly Inline[] } => {
  const first = inline[0];
  const said = first?.kind === "text" ? ANSWER_WORDS.exec(first.text) : null;
  if (first?.kind !== "text" || said === null) return { answer: CRITERION_ANSWERS.notChecked, proof: inline };
  const rest = first.text.slice(said[0].length);
  const proof = [...(rest === "" ? [] : [{ ...first, text: rest }]), ...inline.slice(1)];
  const word = (said[1] ?? "").toLowerCase();
  const answer = word === "met" ? CRITERION_ANSWERS.met : word === "not met" ? CRITERION_ANSWERS.notMet : CRITERION_ANSWERS.notChecked;
  // "Met" with nothing to show for it is a claim, not an answer.
  const proven = plainText(proof).trim() !== "";
  return { answer: answer === CRITERION_ANSWERS.met && !proven ? CRITERION_ANSWERS.notChecked : answer, proof };
};

/**
 * An item's done criteria, each with the receipt's answer: the criteria in the order the item
 * wrote them, the answers in the order the receipt's Done criteria section lists them. A
 * criterion the receipt does not answer is not checked. When the item's own criteria are not at
 * hand, the answers stand alone under their numbers.
 */
export const answeredCriteria = (promised: readonly string[], blocks: readonly Block[]): AnsweredCriterion[] => {
  const answers = blocks.flatMap((block) => (block.kind === "list" ? block.items.map((item) => answerOf(item.inline)) : []));
  const count = promised.length > 0 ? promised.length : answers.length;
  return Array.from({ length: count }, (_, index) => ({
    number: index + 1,
    text: promised[index] ?? "",
    answer: answers[index]?.answer ?? CRITERION_ANSWERS.notChecked,
    proof: answers[index]?.proof ?? [],
  }));
};
