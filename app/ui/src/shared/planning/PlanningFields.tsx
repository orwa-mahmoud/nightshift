import type { AgentInfo } from "@contracts/agents";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Group, Select, Stack, Switch, Text } from "@mantine/core";
import { IconDownload, IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { sameSkill, useSkills } from "../skills/api";
import { skillOfValue, skillValueOf, useSkillGroups, useSourceName } from "../skills/choices";
import { IN_POPOVER } from "../ui/in-popover";
import { BRAINSTORM, hasSkill, type Planning, withSkill } from "./planning";

/** One skill chosen for the conversation, and the way to take it off; one its source no longer offers says so. */
const ChosenSkill = ({ skill, about, source, onRemove }: Readonly<{ skill: SkillRef; about: string | null; source: string; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tSkills } = useTranslation(NAMESPACES.characters);
  return (
    <Group component="li" gap="xs" wrap="nowrap" justify="space-between" align="flex-start" data-testid="planning-skill" data-key={skill.key}>
      <Stack gap={0} style={{ minWidth: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="xs" fw={600} dir="ltr" truncate>{skill.key}</Text>
          <Text size="xs" c="dimmed" truncate>{source}</Text>
          {about === null && <Badge size="xs" color="orange" variant="light" style={{ flex: "none" }}>{tSkills("skills.missing")}</Badge>}
        </Group>
        <Text size="xs" c="dimmed" lineClamp={2} dir="auto">{about ?? t("planning.gone")}</Text>
      </Stack>
      <ActionIcon size="sm" variant="subtle" color="gray" aria-label={t("planning.takeOff", { key: skill.key })} onClick={onRemove}>
        <IconX size={14} />
      </ActionIcon>
    </Group>
  );
};

/** Why the agent's plan mode cannot be turned on, or what it does. */
const usePlanModeWords = (agent: AgentInfo | null): string => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (agent === null) return t("planning.planMode.asking");
  return t(agent.capabilities.chatPlanMode ? "planning.planMode.about" : "planning.planMode.none", { agent: agent.title });
};

/**
 * How a conversation plans, for the person to choose: working the idea out first with the skill
 * Nightshift ships, the agent's own plan mode where it has one, and any other skill, with the way to
 * import one that is not in the list yet.
 */
export const PlanningFields = ({ planning, agent, onPlanMode, onSkills, onImport, inPopover = false, busy = false }: Readonly<{
  planning: Planning;
  /** The agent it runs on; null while that is not known. */
  agent: AgentInfo | null;
  onPlanMode: (on: boolean) => void;
  onSkills: (skills: readonly SkillRef[]) => void;
  onImport: () => void;
  inPopover?: boolean;
  /** A choice is on its way. */
  busy?: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tSkills } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const listing = useSkills().data;
  const sourceName = useSourceName();
  const planModeWords = usePlanModeWords(agent);
  const { planMode, skills } = planning;
  const offered = (skill: SkillRef) => listing?.skills.find((each) => sameSkill(each, skill));
  const others = skills.filter((skill) => !sameSkill(skill, BRAINSTORM));
  const groups = useSkillGroups(listing, [...skills, BRAINSTORM]);
  // A plugin from before the skill shipped has none to offer.
  const brainstorms = hasSkill(skills, BRAINSTORM);
  const canBrainstorm = brainstorms || offered(BRAINSTORM) !== undefined;
  const hasPlanMode = agent?.capabilities.chatPlanMode === true;
  return (
    <Stack gap="sm" data-testid="planning-fields">
      {canBrainstorm && (
        <Switch size="sm" label={t("planning.brainstorm.label")} description={t("planning.brainstorm.about")} checked={brainstorms} disabled={busy} onChange={(event) => { onSkills(withSkill(skills, BRAINSTORM, event.currentTarget.checked)); }} />
      )}
      <Switch size="sm" label={t("planning.planMode.label")} description={planModeWords} checked={planMode} disabled={busy || (!hasPlanMode && !planMode)} onChange={(event) => { onPlanMode(event.currentTarget.checked); }} />
      <Stack gap={6}>
        <Text size="sm">{t("planning.skills.label")}</Text>
        {others.length > 0 && (
          <Stack component="ul" gap={6} m={0} p={0} style={{ listStyle: "none" }}>
            {others.map((skill) => (
              <ChosenSkill
                key={skillValueOf(skill)}
                skill={skill}
                about={listing === undefined ? "" : (offered(skill)?.description ?? null)}
                source={listing === undefined ? "" : sourceName(listing.sources.find((source) => source.id === skill.source))}
                onRemove={() => { onSkills(withSkill(skills, skill, false)); }}
              />
            ))}
          </Stack>
        )}
        <Group gap="xs" wrap="nowrap">
          {groups.length > 0 && (
            <Select
              // A new picker after each change, so the words that found the last skill do not stay in it.
              key={skills.map(skillValueOf).join(" ")}
              size="xs"
              style={{ flex: 1, minWidth: 0 }}
              aria-label={tSkills("skills.add")}
              placeholder={tSkills("skills.add")}
              data={groups}
              value={null}
              disabled={busy}
              onChange={(value) => { if (value !== null) onSkills(withSkill(skills, skillOfValue(value), true)); }}
              nothingFoundMessage={tCommon("states.noMatch")}
              searchable
              {...(inPopover ? { comboboxProps: IN_POPOVER } : {})}
            />
          )}
          <Button size="xs" variant="light" style={{ flex: "none" }} leftSection={<IconDownload size={14} aria-hidden />} disabled={busy} onClick={onImport}>
            {tSkills("skills.import.open")}
          </Button>
        </Group>
      </Stack>
    </Stack>
  );
};
