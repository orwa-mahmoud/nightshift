import type { Character } from "@contracts/characters";
import type { Assignment, NamedCharacter, Seat } from "@contracts/plans";
import { NO_CHARACTER } from "@contracts/plans";
import type { SkillRef } from "@contracts/skills";
import { sameSkill } from "@shared/skills/api";

/** What the lines about one place say, its own first, then each wider one. */
export type SaidLines = readonly (Assignment | null)[];

type CharacterChoice = NamedCharacter | typeof NO_CHARACTER;

/** The agent a line names; null when it leaves that to a wider one. */
export const seatSaid = (said: Assignment | null | undefined): Seat | null =>
  said?.host === undefined ? null : { host: said.host, ...(said.connection === undefined ? {} : { connection: said.connection }), ...(said.model === undefined ? {} : { model: said.model }), ...(said.effort === undefined ? {} : { effort: said.effort }) };

/** The character a choice names; null for no character and for no choice. */
export const namedIn = (choice: CharacterChoice | undefined | null): NamedCharacter | null => (choice === undefined || choice === null || choice === NO_CHARACTER ? null : choice);

/** A line without the parts that say nothing; null when none is left, so the line itself goes. */
const tidy = (said: Assignment): Assignment | null => {
  const { character, skills = [] } = said;
  const kept: Assignment = { ...seatSaid(said), ...(character === undefined ? {} : { character }), ...(skills.length === 0 ? {} : { skills }) };
  return Object.keys(kept).length === 0 ? null : kept;
};

/** The line on another agent, its character and skills as they were; null leaves the agent to a wider line. */
export const onSeat = (said: Assignment | null, seat: Seat | null): Assignment | null => tidy({ ...(said?.character === undefined ? {} : { character: said.character }), ...(said?.skills === undefined ? {} : { skills: said.skills }), ...seat });

/** The line acting as another character, on that character's own skills. */
export const actingAs = (said: Assignment | null, character: CharacterChoice | undefined): Assignment | null => tidy({ ...seatSaid(said), ...(character === undefined ? {} : { character }) });

/** The character in force and how many lines reach it. */
const reachOf = (lines: SaidLines): { readonly choice: CharacterChoice | undefined; readonly reached: SaidLines } => {
  const at = lines.findIndex((line) => line?.character !== undefined);
  return at === -1 ? { choice: undefined, reached: lines } : { choice: lines[at]?.character, reached: lines.slice(0, at + 1) };
};

export const characterSaid = (lines: SaidLines): CharacterChoice | undefined => reachOf(lines).choice;

/** The skills that are on: the character's own, then each line's switches, the narrowest last. */
const skillsOn = (lines: SaidLines, character: Character | undefined): readonly SkillRef[] =>
  reachOf(lines).reached.toReversed().reduce<readonly SkillRef[]>(
    (on, line) => (line?.skills ?? []).reduce<readonly SkillRef[]>((now, skill) => [...now.filter((each) => !sameSkill(each, skill)), ...(skill.on ? [{ source: skill.source, key: skill.key }] : [])], on),
    (character?.skills ?? []).filter((skill) => skill.enabled).map(({ source, key }) => ({ source, key })),
  );

/** A skill as an assignment shows it: whether it is on, and whether this line's own switch says so. */
export interface ShownSkill extends SkillRef {
  readonly on: boolean;
  readonly switched: boolean;
}

/** Every skill of the character and every other one these lines switch, in that order. */
export const skillsShown = (lines: SaidLines, character: Character | undefined): readonly ShownSkill[] => {
  const on = skillsOn(lines, character);
  const own = lines[0]?.skills ?? [];
  const named = [...(character?.skills ?? []), ...reachOf(lines).reached.flatMap((line) => line?.skills ?? [])];
  return named
    .filter((skill, at) => named.findIndex((each) => sameSkill(each, skill)) === at)
    .map(({ source, key }) => ({ source, key, on: on.some((each) => sameSkill(each, { source, key })), switched: own.some((each) => sameSkill(each, { source, key })) }));
};

/** The first line with a skill switched: a switch that says what holds without it is left out. */
export const switching = (lines: SaidLines, character: Character | undefined, skill: SkillRef, on: boolean): Assignment | null => {
  const [own = null, ...wider] = lines;
  const others = (own?.skills ?? []).filter((each) => !sameSkill(each, skill));
  const without = tidy({ ...own, skills: others });
  const holds = skillsOn([without, ...wider], character).some((each) => sameSkill(each, skill));
  return holds === on ? without : tidy({ ...own, skills: [...others, { source: skill.source, key: skill.key, on }] });
};
