import { describe, expect, it } from "vitest";
import { subjectsOf } from "./condensed";

const CONDENSED = `Covers: day, night

### door colours
Covers: day
Removed: none
Now: Doors are blue,
as the gate is.
Why: They are seen together.
Detail: [door colours](history/door-colours.md)

### lamps
Now: One lamp a room.
`;

describe("the condensed history", () => {
  it("has each subject once, with the decision in force and its own file's details", () => {
    const { lead, subjects } = subjectsOf(CONDENSED, [{ name: "door-colours", text: "Tried white." }, { name: "gate-hinges", text: "Oil them." }]);
    expect(lead).toBe("");
    expect(subjects.map(({ name, fields, details }) => [name, fields.get("Now"), details])).toEqual([
      ["door colours", "Doors are blue,\nas the gate is.", "Tried white."],
      ["lamps", "One lamp a room.", null],
      ["gate hinges", undefined, "Oil them."],
    ]);
  });

  it("keeps a history written as plain words as its words", () => {
    expect(subjectsOf("The export shift is the only one.", [])).toEqual({ lead: "The export shift is the only one.", subjects: [] });
  });
});
