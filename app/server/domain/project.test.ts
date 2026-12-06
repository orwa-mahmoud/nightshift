import { describe, expect, it } from "vitest";
import { projectIdOf, projectNameOf } from "./project.js";

describe("project identity", () => {
  it("gives the same path the same id and different paths different ids", () => {
    expect(projectIdOf("/a/b")).toBe(projectIdOf("/a/b"));
    expect(projectIdOf("/a/b")).not.toBe(projectIdOf("/a/c"));
  });

  it("names a project by its folder on POSIX and Windows paths", () => {
    expect(projectNameOf("/home/ana/work/api/")).toBe("api");
    expect(projectNameOf("C:\\Users\\ana\\site")).toBe("site");
  });
});
