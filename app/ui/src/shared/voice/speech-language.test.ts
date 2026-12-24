import { describe, expect, it } from "vitest";
import { speakable } from "./speech-language";

describe("a message as it is spoken", () => {
  it("says a link's words alone, also when its path holds parentheses", () => {
    expect(speakable("See [the page](app/(auth)/page.tsx) and [the site](https://example.com), then go on.")).toBe("See the page and the site, then go on.");
  });
});
