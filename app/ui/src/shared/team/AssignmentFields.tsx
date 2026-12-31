import { seatOf, seatText } from "@contracts/agents";
import type { Character, CharacterSeat } from "@contracts/characters";
import type { Assignment, PlanAgent, ReviewAssignment, Seat } from "@contracts/plans";
import { NO_CHARACTER, REVIEW_CHOICES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Collapse, Group, Select, SimpleGrid, Stack, Switch, Text } from "@mantine/core";
import { seatFrom } from "@shared/agents/seat-from";
import { ModelFlag } from "@shared/agents/ModelFlag";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useCharacters } from "@shared/characters/api";
import { seatChoiceOf, useCharacterLookup, usePlainView } from "@shared/characters/characters";
import { useFormat } from "@shared/format";
import { sameSkill, useSkills } from "@shared/skills/api";
import { skillOfValue, skillValueOf, useSkillGroups, useSourceName } from "@shared/skills/choices";
import { withSaved } from "@shared/ui/choices";
import { QueryState } from "@shared/ui/QueryState";
import { useClearButton } from "@shared/ui/use-clear-button";
import { IconChevronDown } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { atEffort, choiceOfSeat, seatOfChoice } from "@shared/agents/seat-choice";
import { reviewerSaid } from "./lines";
import { actingAs, characterSaid, namedIn, onSeat, type SaidLines, seatSaid, type ShownSkill, skillsShown, switching } from "./said";
import { EffortField, SeatSelect, useKeptEffort } from "./SeatPick";
import { seatOfAgent, useAgentWords } from "./use-words";

/** Writes the model chosen for this line with the effort `keepEffort` leaves it, or that nobody reviews. */
const modelPicked = (value: string | null, own: Assignment | null, keepEffort: (from: Seat | null, to: Seat) => Seat, onChange: (next: ReviewAssignment | null) => void): void => {
  if (value === REVIEW_CHOICES.none) onChange(REVIEW_CHOICES.none);
  else onChange(onSeat(own, value === null ? null : keepEffort(seatSaid(own), seatOfChoice(value))));
};

/** Writes the effort chosen for the model this line names. */
const effortPicked = (effort: string | null, seat: ReturnType<typeof seatSaid>, own: Assignment | null, onChange: (next: ReviewAssignment | null) => void): void => {
  if (seat !== null) onChange(onSeat(own, atEffort(seat, effort)));
};

/** The choice of the agent and model that will really work here. */
const choiceOfAgent = (agent: PlanAgent) =>
  choiceOfSeat(seatOfAgent(agent));

/** Puts the character's preferred seat on this line, when the plan can name it. */
const preferredUsed = (preferred: CharacterSeat | undefined, own: Assignment | null, onChange: (next: ReviewAssignment | null) => void): void => {
  if (preferred === undefined) return;
  const at = seatOf(seatChoiceOf(preferred));
  if (at !== null) onChange(onSeat(own, { ...seatOfChoice(seatText(at)), ...(preferred.effort === null || preferred.model === null ? {} : { effort: preferred.effort }) }));
};

/** Writes the character chosen for this line, or that it acts as none. */
const characterPicked = (value: string | null, characters: readonly Character[], own: Assignment | null, onChange: (next: ReviewAssignment | null) => void): void => {
  const picked = characters.find((each) => each.id === value);
  if (value === null) onChange(actingAs(own, undefined));
  else if (value === NO_CHARACTER) onChange(actingAs(own, NO_CHARACTER));
  else if (picked !== undefined) onChange(actingAs(own, { id: picked.id, name: picked.name }));
};

/** Whether this line itself changed the character, the skills or the seat. */
const changedOnThisLine = (inForce: { readonly name: string } | null, own: Assignment | null, seat: ReturnType<typeof seatSaid>, needsAgent: boolean, named: { readonly id: string } | null): boolean =>
  inForce !== null && ((own?.skills ?? []).length > 0 || (seat !== null && !needsAgent && named !== null));

/** The skills of one assignment: each on or off here alone, and any other one a source offers. */
const SkillSwitches = ({ shown, name, disabled, onSwitch }: Readonly<{ shown: readonly ShownSkill[]; name: string; disabled: boolean; onSwitch: (skill: ShownSkill, on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const skills = useSkills();
  const listing = skills.data;
  const sourceName = useSourceName();
  const groups = useSkillGroups(listing, shown);
  if (listing === undefined) {
    return <QueryState isPending={skills.isPending} error={skills.error} hasData={false} onRetry={() => void skills.refetch()} failureMessage={tCharacters("skills.unreadable")}>{null}</QueryState>;
  }
  const noneToAdd = tCharacters(listing.skills.length === 0 ? "skills.empty" : "skills.noneToAdd");
  return (
    <Stack gap={6} pt={4} data-testid="assignment-skills">
      {shown.map((skill) => {
        const found = listing.skills.find((each) => sameSkill(each, skill));
        const source = sourceName(listing.sources.find((each) => each.id === skill.source));
        return (
          <Group key={skillValueOf(skill)} gap="sm" wrap="nowrap" align="flex-start">
            <Switch size="xs" mt={2} checked={skill.on} disabled={disabled} aria-label={t("agents.skills.use", { skill: skill.key, source, name })} onChange={(event) => { onSwitch(skill, event.currentTarget.checked); }} />
            <Stack gap={0} miw={0}>
              <Group gap={6}>
                <Text size="sm" dir="ltr">{skill.key}</Text>
                <Text size="xs" c="dimmed">{source}</Text>
                {skill.switched && <Badge size="xs" variant="light">{t("agents.skills.here")}</Badge>}
                {found === undefined && <Badge size="xs" variant="light" color="orange">{tCharacters("skills.missing")}</Badge>}
              </Group>
              {found !== undefined && <Text size="xs" c="dimmed" lineClamp={1} dir="auto">{found.description}</Text>}
            </Stack>
          </Group>
        );
      })}
      <Select key={shown.map(skillValueOf).join(" ")} size="xs" maw={320} aria-label={t("agents.skills.addFor", { name })} placeholder={tCharacters("skills.add")} description={groups.length === 0 ? noneToAdd : undefined} inputWrapperOrder={["input", "description"]} nothingFoundMessage={tCommon("states.noMatch")} data={groups} value={null} disabled={disabled || groups.length === 0} onChange={(value) => { if (value !== null) onSwitch({ ...skillOfValue(value), on: false, switched: false }, true); }} searchable />
    </Stack>
  );
};

/** The skills in use, in one line. */
const NamedSkills = ({ skills }: Readonly<{ skills: readonly ShownSkill[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const using = skills.filter((skill) => skill.on).map(({ key }) => key);
  return (
    <Text size="xs" c="dimmed" data-testid="assignment-skills-named">{using.length === 0 ? t("skills.none") : t("skills.using", { skills: format.names(using) })}</Text>
  );
};

/**
 * Who one line of a plan names: the agent and its model, the character it acts as and the skills
 * it has here. What is left out is shown as it will be, and nothing chosen here changes the
 * character itself or another assignment.
 */
export const AssignmentFields = ({ projectId, name, said, wider, agent, unset, choices, offersNobody = false, needsAgent = false, skillsElsewhere = false, disabled, onChange }: Readonly<{
  projectId: string;
  /** What the fields are named by for a screen reader, such as "Judge 2". */
  name: string;
  said: ReviewAssignment | null;
  /** The lines that speak for this one where it is silent, the nearest first. */
  wider: SaidLines;
  agent: PlanAgent | undefined;
  /** What stands where this line names no agent. */
  unset: string;
  choices: readonly ModelChoice[];
  /** Also offers that nobody works here: a review. */
  offersNobody?: boolean;
  /** It cannot be left to a wider line: it takes over from that one. */
  needsAgent?: boolean;
  disabled: boolean;
  /** Its skills are changed on a line of their own: here they are only named. */
  skillsElsewhere?: boolean;
  onChange: (next: ReviewAssignment | null) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const words = useAgentWords(projectId);
  const known = useCharacters();
  const characters = known.data?.characters ?? [];
  const lookup = useCharacterLookup();
  const plain = usePlainView();
  const [showingSkills, setShowingSkills] = useState(false);
  const own: Assignment | null = reviewerSaid(said);
  const nobody = said === REVIEW_CHOICES.none;
  const lines: SaidLines = [own, ...wider];
  const seat = seatSaid(own);
  const choice = choiceOfSeat(own);
  const keepEffort = useKeptEffort();
  const ownCharacter = own?.character;
  const named = namedIn(ownCharacter);
  const inForce = namedIn(characterSaid(lines));
  const character = lookup(inForce?.id ?? null);
  const inheritedCharacter = characterSaid(wider);
  const skills = skillsShown(lines, character);
  // The first seat the character prefers that the agent offers.
  const preferred = character?.preferredSeats.find((each) => choices.some((offered) => offered.value === seatChoiceOf(each)));
  const worksOn = seat === null && agent !== undefined ? choiceOfAgent(agent) : choice;
  const suggests = preferred !== undefined && worksOn !== seatChoiceOf(preferred);
  const changedHere = changedOnThisLine(inForce, own, seat, needsAgent, named);
  // A model no list holds any more, or an agent of the project's own, stays where it is chosen.
  const modelLines = withSaved([...(offersNobody ? [{ value: REVIEW_CHOICES.none, label: t("reviewNone") }] : []), ...choices], [choice], (value) => words.nameOf(seatOfChoice(value)));
  const usePreferred = () => { preferredUsed(preferred, own, onChange); };
  const usable = characters.filter((each) => !each.retired || each.id === named?.id);
  const characterData = [
    { value: NO_CHARACTER, label: t("agents.noCharacter") },
    ...usable.map((each) => ({ value: each.id, label: each.retired ? tCharacters("pick.retiredName", { name: each.name }) : each.name })),
    ...(named === null || lookup(named.id) !== undefined ? [] : [{ value: named.id, label: known.data === undefined ? named.name : t("agents.notHere", { character: named.name }) }]),
  ];
  const aboutCharacters = (): string | undefined => {
    if (known.data === undefined) return known.isError ? t("agents.charactersUnread") : undefined;
    return usable.length === 0 ? t("agents.noCharacters") : undefined;
  };
  const inheritsCharacter = namedIn(inheritedCharacter);
  const characterField = t("agents.fields.characterOf", { name });
  const clearCharacter = useClearButton({ "aria-label": characterField });
  return (
    <Stack gap="xs" data-testid="assignment-fields">
      <SimpleGrid cols={{ base: 1, sm: plain ? 2 : 3 }} spacing="sm" verticalSpacing="xs">
        <SeatSelect size="xs" label={t("agents.fields.model")} aria-label={t("agents.fields.modelOf", { name })} placeholder={unset} choices={choices} lines={modelLines} value={nobody ? REVIEW_CHOICES.none : choice} onChange={(value) => { modelPicked(value, own, keepEffort, onChange); }} clearable={!needsAgent} disabled={disabled} />
        {!nobody && (
          <EffortField
            size="xs"
            label={t("agents.fields.effort")}
            aria-label={t("agents.fields.effortOf", { name })}
            placeholder={agent?.effort?.value}
            seat={seat}
            onChange={(effort) => { effortPicked(effort, seat, own, onChange); }}
            disabled={disabled}
          />
        )}
        {!nobody && !plain && (
          <Select
            size="xs"
            label={t("agents.fields.character")}
            aria-label={characterField}
            placeholder={inheritsCharacter === null ? t("agents.noCharacter") : t("fromPlan", { seat: inheritsCharacter.name })}
            description={aboutCharacters()}
            inputWrapperOrder={["label", "input", "description"]}
            nothingFoundMessage={tCommon("states.noMatch")}
            data={characterData}
            value={named?.id ?? (ownCharacter === NO_CHARACTER ? NO_CHARACTER : null)}
            onChange={(value) => { characterPicked(value, characters, own, onChange); }}
            clearable
            clearButtonProps={clearCharacter}
            allowDeselect={false}
            searchable
            disabled={disabled}
          />
        )}
      </SimpleGrid>
      <ModelFlag seat={seat} />
      {!nobody && !plain && (
        <Group gap="xs">
          {!skillsElsewhere && <Button size="compact-xs" variant="subtle" color="gray" aria-expanded={showingSkills} rightSection={<IconChevronDown size={12} style={{ transform: showingSkills ? "rotate(180deg)" : undefined }} />} onClick={() => { setShowingSkills(!showingSkills); }}>
            {skills.length === 0 ? t("agents.skills.none") : t("agents.skills.label", { on: skills.filter((skill) => skill.on).length, total: skills.length })}
          </Button>}
          {suggests && character !== undefined && (
            <Button size="compact-xs" variant="light" disabled={disabled} onClick={usePreferred} data-testid="use-preferred">
              {t("agents.usePreferred", { character: character.name, agent: words.nameOf(seatFrom({ ...preferred, effort: null })) })}
            </Button>
          )}
          {changedHere && inForce !== null && (
            <Button size="compact-xs" variant="subtle" disabled={disabled} onClick={() => {
              const kept = named === null ? null : actingAs(null, named);
              onChange(needsAgent || named === null ? onSeat(kept, seat) : actingAs(null, named));
            }}>
              {t("agents.reset", { character: character?.name ?? inForce.name })}
            </Button>
          )}
        </Group>
      )}
      {!nobody && skillsElsewhere && <NamedSkills skills={skills} />}
      <Collapse expanded={showingSkills && !nobody && !plain}>
        {showingSkills && <SkillSwitches shown={skills} name={name} disabled={disabled} onSwitch={(skill, on) => { onChange(switching(lines, character, skill, on)); }} />}
      </Collapse>
    </Stack>
  );
};
