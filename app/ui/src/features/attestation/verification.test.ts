import { describe, expect, it } from "vitest";
import { disputeArgument } from "./requests";
import { sameFingerprint } from "./verification";

describe("comparing a fingerprint read out of band", () => {
  it("ignores only the spaces a person adds while reading, never case or other characters", () => {
    expect(sameFingerprint("SHA256:AbCd1234", "SHA256:AbCd 12\n34")).toBe(true);
    expect(sameFingerprint("SHA256:AbCd1234", "SHA256:abcd1234")).toBe(false);
    expect(sameFingerprint("SHA256:AbCd1234", "SHA256-AbCd1234")).toBe(false);
    expect(sameFingerprint("SHA256:AbCd1234", "   ")).toBe(false);
  });
});

describe("an agent's dispute", () => {
  it("names an action verification listed and says why", () => {
    expect(disputeArgument({ actionId: "a1", reason: " replayed " }, ["a1"])).toEqual({ actionId: "a1", reason: "replayed" });
    expect(() => disputeArgument({ actionId: "a9", reason: "x" }, ["a1"])).toThrow(/there is no recorded action named a9; there are a1/);
    expect(() => disputeArgument({ actionId: "a1", reason: " " }, ["a1"])).toThrow(/reason must be non-empty/);
  });
});
