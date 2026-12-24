import { cutText } from "@core/cut-text";

/**
 * Quotes and replies are part of a message's own text, as Markdown quote blocks at its start, so
 * the agent reads them as quotes on every host, a transcript keeps them, and a message waiting in
 * the line carries them. A reply opens with one fixed line naming the message it answers, which
 * the thread reads back to link the two.
 */

/** The message a reply answers: its number in the conversation and a few of its words. */
export interface ReplyTarget {
  readonly seq: number;
  readonly excerpt: string;
}

export interface MessageParts {
  readonly reply: ReplyTarget | null;
  readonly quotes: readonly string[];
  /** What the person wrote themselves. */
  readonly body: string;
}

/** How much of a message a reply shows of what it answers. */
const EXCERPT_CHARS = 160;

const REPLY_LINE = /^> In reply to message (\d+):$/;

/** The opening of a message, on one line, cut where it runs long. */
export const excerptOf = (text: string): string => {
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > EXCERPT_CHARS ? `${cutText(line, EXCERPT_CHARS).trimEnd()}…` : line;
};

const quoted = (text: string): string =>
  text
    .split("\n")
    .map((line) => (line === "" ? ">" : `> ${line}`))
    .join("\n");

const unquoted = (lines: readonly string[]): string => lines.map((line) => line.replace(/^> ?/, "")).join("\n");

/** The text that is sent: what is answered, then each quote, then the person's own words. */
export const composeMessage = ({ reply, quotes, body }: MessageParts): string =>
  [...(reply === null ? [] : [`> In reply to message ${String(reply.seq)}:\n${quoted(reply.excerpt)}`]), ...quotes.map(quoted), body.trim()].filter((part) => part !== "").join("\n\n");

/** A sent message read back into what it answers, what it quotes and what the person wrote. */
export const parseMessage = (text: string): MessageParts => {
  const blocks = text.split(/\n{2,}/);
  const quotes: string[] = [];
  let reply: ReplyTarget | null = null;
  let taken = 0;
  /** What is left of the text after the quotes, its own blank lines as they were written. */
  let body = text;
  for (const block of blocks) {
    const lines = block.split("\n");
    if (!lines.every((line) => line.startsWith(">"))) break;
    const answered = taken === 0 ? REPLY_LINE.exec(lines[0] ?? "") : null;
    if (answered === null) quotes.push(unquoted(lines));
    else reply = { seq: Number(answered[1]), excerpt: unquoted(lines.slice(1)) };
    taken += 1;
    body = body.slice(block.length).replace(/^\n+/, "");
  }
  // A message that is nothing but quotes keeps them as its words: nothing is hidden from the reader.
  if (taken === blocks.length) return { reply: null, quotes: [], body: text };
  return { reply, quotes, body };
};
