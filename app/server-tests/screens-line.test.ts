import { describe, expect, it } from "vitest";
import { lineProblem } from "../tools/screens-line.ts";

const published = { version: "0.3.0", contract: "a" };

describe("a release of the screens", () => {
  it("is refused as a patch when it is built for another core contract, and names the version to take", () => {
    expect(lineProblem({ version: "0.3.1", contract: "b" }, published)).toContain("release them as 0.4.0");
  });

  it.each([
    ["a patch for the same contract", { version: "0.3.1", contract: "a" }],
    ["a new minor for another contract", { version: "0.4.0", contract: "b" }],
    ["work on the next contract before its version is set", { version: "0.3.0", contract: "b" }],
  ])("is allowed: %s", (_, next) => {
    expect(lineProblem(next, published)).toBeUndefined();
  });
});
