/** One `## ` section of an entry: its heading and everything under it, as written. */
export interface EntrySection {
  readonly heading: string;
  readonly body: string;
}

/** An entry's text below its title, taken apart: what comes before the first section, then each section. */
export interface EntryParts {
  readonly intro: string;
  readonly sections: readonly EntrySection[];
}

/** The heading an entry keeps the agent's own lines under. A person's page leaves the section out; its form keeps it. */
export const AGENT_SECTION = "For the agent";

const SECTION = /^## (.*)$/;
const FENCE = /^(```|~~~)/;

/**
 * The text below an entry's title as its sections. A `## ` line inside a fenced block belongs to
 * the block, so an item written in a `text` fence stays whole. Joining the parts gives the text back
 * exactly as it was.
 */
export const splitSections = (text: string): EntryParts => {
  const lines = text.split("\n");
  const sections: { heading: string; lines: string[] }[] = [];
  const intro: string[] = [];
  let fenced = false;
  for (const line of lines) {
    if (FENCE.test(line.trimStart())) fenced = !fenced;
    const heading = fenced ? null : SECTION.exec(line);
    if (heading !== null) sections.push({ heading: heading[1] ?? "", lines: [] });
    else (sections.at(-1)?.lines ?? intro).push(line);
  }
  return { intro: intro.join("\n"), sections: sections.map((section) => ({ heading: section.heading, body: section.lines.join("\n") })) };
};

/** The parts back as one text, each section under its `## ` heading. */
export const joinSections = (parts: EntryParts): string =>
  [parts.intro, ...parts.sections.map((section) => `## ${section.heading}\n${section.body}`)].join("\n");

/** The first fenced block of a section's body, without its fence lines: the ready item a shift entry puts in a plan. */
export const fencedBlock = (body: string): string | null => {
  const lines = body.split("\n");
  const start = lines.findIndex((line) => FENCE.test(line.trimStart()));
  if (start < 0) return null;
  const end = lines.findIndex((line, index) => index > start && FENCE.test(line.trimStart()));
  return lines.slice(start + 1, end < 0 ? undefined : end).join("\n");
};

/** An entry's text as a form edits it: the heading's own line apart from everything around it. */
export interface SplitText {
  readonly before: string;
  /** The heading's line as written; null when the text has none. */
  readonly heading: string | null;
  readonly after: string;
}

/** The text around an entry's heading line; a text with no heading is all `after`. */
export const splitHeading = (text: string): SplitText => {
  const lines = text.split("\n");
  const at = lines.findIndex((line) => line.startsWith("# "));
  if (at < 0) return { before: "", heading: null, after: text };
  return { before: lines.slice(0, at).join("\n"), heading: lines[at] ?? null, after: lines.slice(at + 1).join("\n") };
};

/** The entry's whole text again, as `splitHeading` took it apart. The save writes the form's title and description into the heading. */
export const joinHeading = ({ before, heading, after }: SplitText): string => [...(before === "" ? [] : [before]), ...(heading === null ? [] : [heading]), after].join("\n");
