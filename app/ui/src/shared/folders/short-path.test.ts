import { describe, expect, it } from "vitest";
import { shortPath } from "./short-path";

const PLACES = { from: "/home/me/work/harbor", home: "/home/me" };

describe("a path as a setting keeps it", () => {
  it("starts at the folder it is read from, else at the home folder, and stays whole outside both", () => {
    expect(shortPath("/home/me/work/harbor/checks/ours", PLACES)).toBe("checks/ours");
    expect(shortPath("/home/me/checks", PLACES)).toBe("~/checks");
    expect(shortPath("/srv/checks", PLACES)).toBe("/srv/checks");
  });

  it("does not take a folder whose name only begins like that one for one inside it", () => {
    expect(shortPath("/home/me/work/harbor-old/checks", PLACES)).toBe("~/work/harbor-old/checks");
  });
});
