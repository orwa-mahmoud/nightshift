import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { takeAnswer } from "./take-answer";

const KEY = ["agent"];

describe("what a change answered, while a read from before it is on its way", () => {
  it("is not put back to what was true before the change", async () => {
    const reads: ((state: string) => void)[] = [];
    const shown: (string | undefined)[] = [];
    const client = new QueryClient();
    const observer = new QueryObserver<string>(client, { queryKey: KEY, queryFn: () => new Promise<string>((resolve) => { reads.push(resolve); }) });
    const stop = observer.subscribe(({ data }) => { if (shown.at(-1) !== data) shown.push(data); });
    takeAnswer(client, KEY, "signed in");
    reads[0]?.("signed out");
    await Promise.resolve();
    reads[1]?.("signed in, and changed elsewhere since");
    await expect.poll(() => shown.at(-1)).toBe("signed in, and changed elsewhere since");
    expect(shown).not.toContain("signed out");
    stop();
  });
});
