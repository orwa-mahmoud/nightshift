import { describe, expect, it } from "vitest";
import { parseProjectList } from "./project-list.js";

describe("parseProjectList", () => {
  it("keeps absolute paths once, in order, and skips everything else", () => {
    const text = [
      "/home/ana/work/api",
      "",
      "# a comment",
      "relative/path",
      "/home/ana/work/api",
      "C:\\Users\\ana\\site",
      "  /home/ana/work/web  ",
    ].join("\r\n");
    expect(parseProjectList(text)).toEqual(["/home/ana/work/api", "C:\\Users\\ana\\site", "/home/ana/work/web"]);
  });

  it("reads an empty list as no projects", () => {
    expect(parseProjectList("")).toEqual([]);
  });
});
