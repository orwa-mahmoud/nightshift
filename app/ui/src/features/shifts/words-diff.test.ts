import { describe, expect, it } from "vitest";
import { RUNS, wordsDiff } from "./words-diff";

const shown = (before: string, after: string) => wordsDiff(before, after).map(({ kind, text }) => (kind === RUNS.same ? text : `${kind === RUNS.added ? "+" : "-"}[${text}]`)).join("");

describe("the old and the new text as one", () => {
  it("marks the words that were added and removed, and leaves the rest", () => {
    expect(shown("Wire one lamp.", "Wire two lamps.")).toBe("Wire -[one lamp]+[two lamps].");
    expect(shown("Wire it.", "Wire it and test it.")).toBe("Wire it+[ and test it].");
    expect(shown("", "New.")).toBe("+[New.]");
    expect(shown("Old.", "")).toBe("-[Old.]");
    expect(shown("Same.", "Same.")).toBe("Same.");
  });

  it("finds the changed word where a language writes none apart", () => {
    expect(shown("今日は東京へ行く", "今日は大阪へ行く")).toBe("今日は-[東京]+[大阪]へ行く");
  });

  it("gives both texts back whole, also for one too long to compare word by word", () => {
    for (const [before, after] of [["a b  c\n- d", "b c\n\n- d e"], ["old ".repeat(3000), "new ".repeat(3000)]] as const) {
      const runs = wordsDiff(before, after);
      const side = (without: string) => runs.filter(({ kind }) => kind !== without).map(({ text }) => text).join("");
      expect([side(RUNS.added), side(RUNS.removed)]).toEqual([before, after]);
    }
  });
});
