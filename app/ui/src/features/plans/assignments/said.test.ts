import { describe, expect, it } from "vitest";
import { characterOf } from "../../../../test/characters";
import { actingAs, onSeat, type SaidLines, skillsShown, switching } from "./said";

const ADA = { id: "k3x9", name: "Ada" };
const PDF = { source: "personal", key: "pdf" };
const CHARTS = { source: "personal", key: "charts" };
const SQL = { source: "lib", key: "sql" };
const ada = characterOf("k3x9", "Ada", { skills: [{ ...PDF, enabled: true }, { ...CHARTS, enabled: false }] });

const on = (lines: SaidLines) => skillsShown(lines, ada).filter((skill) => skill.on).map((skill) => skill.key);

describe("what a plan's line says of its agent", () => {
  it("switches a skill for one assignment, and says nothing once it is back to the character's own", () => {
    const off = switching([{ host: "claude", character: ADA }], ada, PDF, false);
    expect(off).toEqual({ host: "claude", character: ADA, skills: [{ ...PDF, on: false }] });
    expect(on([off])).toEqual([]);
    expect(switching([off], ada, PDF, true)).toEqual({ host: "claude", character: ADA });
    expect(on([switching([{ character: ADA }], ada, SQL, true)])).toEqual(["pdf", "sql"]);
  });

  it("reads a wider line's character and switches under its own, until it names the character itself", () => {
    const plan = { character: ADA, skills: [{ ...CHARTS, on: true }] };
    expect(on([null, plan])).toEqual(["pdf", "charts"]);
    expect(on([{ skills: [{ ...PDF, on: false }] }, plan])).toEqual(["charts"]);
    expect(on([{ character: ADA }, plan])).toEqual(["pdf"]);
    // Off again where the plan has it on: the item's own line has to say so.
    expect(switching([null, plan], ada, CHARTS, false)).toEqual({ skills: [{ ...CHARTS, on: false }] });
  });

  it("changes the agent and keeps the character and skills, and a new character starts on its own", () => {
    const said = { host: "claude", model: "opus", effort: "high", character: ADA, skills: [{ ...PDF, on: false }] };
    expect(onSeat(said, { host: "codex" })).toEqual({ host: "codex", character: ADA, skills: said.skills });
    expect(onSeat(said, null)).toEqual({ character: ADA, skills: said.skills });
    expect(actingAs(said, "none")).toEqual({ host: "claude", model: "opus", effort: "high", character: "none" });
    expect(actingAs({ character: ADA }, undefined)).toBeNull();
  });
});
