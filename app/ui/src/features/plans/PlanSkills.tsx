import { PLAN_PLACES } from "@contracts/plans";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Stack, Text } from "@mantine/core";
import { useCharacterLookup } from "@shared/characters/characters";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { PROFILE_SETTING } from "@shared/settings/fields/ChoiceField";
import { useRuleSettings } from "@shared/settings/rules";
import { sameSkill } from "@shared/skills/api";
import { skillValueOf } from "@shared/skills/choices";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { AddSkill, SkillLine } from "@shared/skills/SkillLine";
import { Part } from "@shared/ui/parts";
import { StateView } from "@shared/ui/StateView";
import { IconX } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useContractTemplates } from "./api";
import { usePlanInHand } from "./assignments/context";
import { characterSaid, namedIn, type ShownSkill, skillsShown, switching } from "./assignments/said";
import { useLine } from "./assignments/use-line";

const COORDINATOR = { place: PLAN_PLACES.coordinator } as const;

/** The profile the plan was made from, once both it and the plan's settings are read: its own choice, or the one in use. */
const usePlanProfile = (projectId: string, planKey: string) => {
  const profiles = useContractTemplates(projectId).data?.profiles;
  const chosen = useRuleSettings(projectId, { kind: "plan", planKey }).data?.settings.find(({ name }) => name === PROFILE_SETTING)?.value;
  return profiles?.find((profile) => (typeof chosen === "string" && chosen !== "" ? profile.key === chosen : profile.inUse));
};

/** Skills that came to the plan the same way, each with the button that takes it off the plan or puts it back. */
const SkillsFrom = ({ title, skills, busy, onUse }: Readonly<{ title: string; skills: readonly ShownSkill[]; busy: boolean; onUse: (skill: SkillRef, on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  if (skills.length === 0) return null;
  return (
    <Part title={title}>
      <Stack component="ul" gap="sm" m={0} p={0} style={{ listStyle: "none" }} aria-label={title}>
        {skills.map((skill) => (
          <SkillLine key={skillValueOf(skill)} skill={skill} off={!skill.on} note={skill.on ? undefined : <Text size="xs" c="dimmed" style={{ flex: "none" }}>{t("skills.notUsed")}</Text>}>
            {skill.on ? (
              <ActionIcon variant="subtle" color="gray" disabled={busy} aria-label={tChat("skills.takeOff", { key: skill.key })} onClick={() => { onUse(skill, false); }}>
                <IconX size={16} />
              </ActionIcon>
            ) : (
              <Button size="compact-xs" variant="light" style={{ flex: "none" }} disabled={busy} aria-label={t("skills.putBackOf", { key: skill.key })} onClick={() => { onUse(skill, true); }}>{t("skills.putBack")}</Button>
            )}
          </SkillLine>
        ))}
      </Stack>
    </Part>
  );
};

/** The Coordinator's line, the character it acts as, and every skill the two name. */
export const usePlanSkills = () => {
  const { plan } = usePlanInHand();
  const lookup = useCharacterLookup();
  const own = plan.team.coordinator;
  const actsAs = namedIn(characterSaid([own]));
  const character = lookup(actsAs?.id ?? null);
  return { own, actsAs, character, shown: skillsShown([own], character) };
};

/** The skills the plan's shift works with, by where each came from, and the way to add one. They are the Coordinator's, which hands items out and works them. */
export const PlanSkills = ({ skills: { own, actsAs, character, shown } }: Readonly<{ skills: ReturnType<typeof usePlanSkills> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const profile = usePlanProfile(projectId, plan.key);
  const { write, pending, problem } = useLine(projectId, plan);
  const { list, askFocus } = useListFocus(pending);
  const [importing, setImporting] = useState(false);
  const has = (skills: readonly SkillRef[] | undefined, skill: SkillRef): boolean => skills?.some((each) => sameSkill(each, skill)) ?? false;
  const profiles = (profile?.skills ?? []).map((skill): ShownSkill => shown.find((each) => sameSkill(each, skill)) ?? { ...skill, on: false, switched: false });
  const characters = shown.filter((skill) => has(character?.skills, skill) && !has(profiles, skill));
  // One added here and taken off again leaves nothing to put back.
  const added = shown.filter((skill) => skill.on && !has(profiles, skill) && !has(characters, skill));
  const use = (skill: SkillRef, on: boolean) => {
    if (!on) askFocus();
    write(COORDINATOR, switching([own], character, skill, on));
  };
  return (
    <Stack gap="lg" maw={760} ref={list} tabIndex={-1} data-testid="plan-skills">
      <Text size="sm" c="dimmed">{t("skills.about")}</Text>
      {profile !== undefined && <SkillsFrom title={t("skills.fromProfile", { profile: profile.title })} skills={profiles} busy={pending} onUse={use} />}
      {actsAs !== null && <SkillsFrom title={t("skills.fromCharacter", { character: character?.name ?? actsAs.name })} skills={characters} busy={pending} onUse={use} />}
      <SkillsFrom title={t("skills.added")} skills={added} busy={pending} onUse={use} />
      {shown.every((skill) => !skill.on) && <Text size="sm">{t("skills.none")}</Text>}
      <AddSkill had={shown.filter((skill) => skill.on)} busy={pending} onAdd={(skill) => { use(skill, true); }} onImport={() => { setImporting(true); }} />
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { use(skill, true); }} />
    </Stack>
  );
};
