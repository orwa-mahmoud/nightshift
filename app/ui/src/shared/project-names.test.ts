import { leftToRight } from "@core/direction";
import { describe, expect, it } from "vitest";
import { projectNames } from "./project-names";

const listed = (...paths: readonly string[]) => paths.map((path) => ({ id: path, name: path.split(/[\\/]/).at(-1) ?? path, path }));

describe("what projects are called side by side", () => {
  it("leaves a name nobody shares alone, and adds the folder to one that is there twice", () => {
    const names = projectNames(listed("/work/harbor", "/play/harbor", "/work/lighthouse"));
    expect([...names.values()]).toEqual([`harbor · ${leftToRight("work")}`, `harbor · ${leftToRight("play")}`, "lighthouse"]);
  });

  it("goes further up where the folders have the same name too, on either path style", () => {
    const names = projectNames(listed("C:\\ann\\code\\harbor", "C:\\ben\\code\\harbor", "/code/harbor"));
    expect([...names.values()]).toEqual([`harbor · ${leftToRight("ann/code")}`, `harbor · ${leftToRight("ben/code")}`, `harbor · ${leftToRight("code")}`]);
  });
});
