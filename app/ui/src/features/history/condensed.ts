import type { HistorySubject } from "@contracts/history";

/** What a condensed subject says, by the field names Organize History writes, in the order a person reads them. */
export const SUBJECT_FIELDS = ["Now", "Why", "Replaced", "Open", "Covers", "Removed"] as const;
export type SubjectField = (typeof SUBJECT_FIELDS)[number];

/** One subject of the condensed history: the decision in force, and its details from the subject's own file. */
export interface Subject {
  readonly name: string;
  readonly fields: ReadonlyMap<SubjectField, string>;
  /** Whatever its block says besides the fields. */
  readonly rest: string;
  readonly details: string | null;
}

const FIELD = /^([A-Z][a-z]+): *([^ ].*)?$/;
/** The name on a subject heading; undefined when the line is not one. */
const headingOf = (line: string): string | undefined => {
  if (!line.startsWith("### ")) return undefined;
  const rest = line.slice(4);
  const name = rest.replace(/^ +/, "");
  if (name !== "") return name;
  return rest.length > 0 ? " " : undefined;
};
/** The line that only points at the details, which show under the subject. */
const DETAIL = "Detail";
const isField = (name: string): name is SubjectField => (SUBJECT_FIELDS as readonly string[]).includes(name);

/** A subject's file name is its name with spaces as hyphens. */
const fileNameOf = (name: string): string => name.trim().toLowerCase().replaceAll(" ", "-");

const subjectOf = (name: string, lines: readonly string[], details: string | null): Subject => {
  const fields = new Map<SubjectField, string>();
  const rest: string[] = [];
  let last: SubjectField | null = null;
  for (const line of lines) {
    const [, key = "", value = ""] = FIELD.exec(line) ?? [];
    if (isField(key)) {
      fields.set(key, value);
      last = key;
    } else if (key === DETAIL) last = null;
    else if (last !== null && line.trim() !== "") fields.set(last, `${fields.get(last) ?? ""}\n${line}`);
    else rest.push(line);
  }
  return { name, fields, rest: rest.join("\n").trim(), details };
};

/** The condensed history as its subjects, each once with its own file's details, and whatever it says before the first. */
export const subjectsOf = (condensed: string | null, files: readonly HistorySubject[]): { readonly lead: string; readonly subjects: readonly Subject[] } => {
  const lead: string[] = [];
  const blocks: { readonly name: string; readonly lines: string[] }[] = [];
  for (const line of (condensed ?? "").split(/\r?\n/)) {
    const name = headingOf(line);
    if (name !== undefined) blocks.push({ name, lines: [] });
    else (blocks.at(-1)?.lines ?? lead).push(line);
  }
  const named = new Set(blocks.map((block) => fileNameOf(block.name)));
  return {
    // The record of which folders were read is for the next cleanup, not for a reader.
    lead: lead.filter((line) => !line.startsWith("Covers:")).join("\n").trim(),
    subjects: [
      ...blocks.map((block) => subjectOf(block.name, block.lines, files.find((file) => file.name.toLowerCase() === fileNameOf(block.name))?.text ?? null)),
      ...files.filter((file) => !named.has(file.name.toLowerCase())).map((file) => ({ name: file.name.replaceAll("-", " "), fields: new Map(), rest: "", details: file.text })),
    ],
  };
};
