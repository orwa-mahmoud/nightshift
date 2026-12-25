import { describe, expect, it } from "vitest";
import { composeMessage, excerptOf, parseMessage } from "./quoting";

describe("quotes and replies in a message's text", () => {
  it("sends what is answered, each quote and the person's words as Markdown, and reads them back", () => {
    const parts = { reply: { seq: 12, excerpt: "Both files are fixed." }, quotes: ["line one\n\nline three", "another"], body: "Which files?" };
    const text = composeMessage(parts);
    expect(text).toBe("> In reply to message 12:\n> Both files are fixed.\n\n> line one\n>\n> line three\n\n> another\n\nWhich files?");
    expect(parseMessage(text)).toEqual(parts);
  });

  it("leaves a plain message, and one that only looks like a reply further down, as written", () => {
    expect(parseMessage("Just words.")).toEqual({ reply: null, quotes: [], body: "Just words." });
    const later = "First.\n\n> In reply to message 3:\n> no";
    expect(parseMessage(later)).toEqual({ reply: null, quotes: [], body: later });
    expect(composeMessage({ reply: null, quotes: [], body: "  Just words.  " })).toBe("Just words.");
  });

  it("keeps a message that is nothing but a quote as its own words", () => {
    expect(parseMessage("> only this")).toEqual({ reply: null, quotes: [], body: "> only this" });
  });

  it("keeps every blank line the person wrote, with a quote above them or without", () => {
    const body = "def one():\n    pass\n\n\ndef two():\n    pass";
    expect(parseMessage(body).body).toBe(body);
    const parts = { reply: null, quotes: ["Which functions?"], body };
    expect(parseMessage(composeMessage(parts))).toEqual(parts);
  });

  it("never cuts an emoji in half", () => {
    expect(excerptOf(`${"a".repeat(159)}😀 and more`)).toBe(`${"a".repeat(159)}…`);
  });

  it("cuts a long message to one short line for a reply", () => {
    expect(excerptOf("a\n  b")).toBe("a b");
    const long = excerptOf("word ".repeat(80));
    expect(long.endsWith("…")).toBe(true);
    expect(long.length).toBeLessThanOrEqual(161);
  });
});
