import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Group, Select, Stack, Text } from "@mantine/core";
import { IconDownload, IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { IN_POPOVER } from "../ui/in-popover";
import { sameSkill, useSkills, withSkill } from "./api";
import { skillOfValue, skillValueOf, useSkillGroups, useSourceName } from "./choices";

/** One skill chosen for the conversation, and the way to take it off; one its source no longer offers says so. */
const ChosenSkill = ({ skill, about, source, onRemove }: Readonly<{ skill: SkillRef; about: string | null; source: string; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tSkills } = useTranslation(NAMESPACES.characters);
  return (
    <Group component="li" gap="xs" wrap="nowrap" justify="space-between" align="flex-start" data-testid="chosen-skill" data-key={skill.key}>
      <Stack gap={0} style={{ minWidth: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="xs" fw={600} dir="ltr" truncate>{skill.key}</Text>
          <Text size="xs" c="dimmed" truncate>{source}</Text>
          {about === null && <Badge size="xs" color="orange" variant="light" style={{ flex: "none" }}>{tSkills("skills.missing")}</Badge>}
        </Group>
        <Text size="xs" c="dimmed" lineClamp={2} dir="auto">{about ?? t("skills.gone")}</Text>
      </Stack>
      <ActionIcon size="sm" variant="subtle" color="gray" aria-label={t("skills.takeOff", { key: skill.key })} onClick={onRemove}>
        <IconX size={14} />
      </ActionIcon>
    </Group>
  );
};

/** The skills of one conversation, or of what it is told they are for, for the person to choose, with the way to import one that is not in the list yet. */
export const ChosenSkills = ({ skills, title, about, onSkills, onImport, inPopover = false, busy = false }: Readonly<{
  skills: readonly SkillRef[];
  /** What the skills are asked for, when it is not the conversation, and what a line under it says. */
  title?: string;
  about?: string;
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
  const groups = useSkillGroups(listing, skills);
  const aboutOf = (skill: SkillRef) => listing?.skills.find((each) => sameSkill(each, skill))?.description ?? null;
  return (
    <Stack gap={6} data-testid="chosen-skills">
      <Stack gap={0}>
        <Text size="sm" fw={500}>{title ?? t("skills.title")}</Text>
        {about !== undefined && <Text size="xs" c="dimmed">{about}</Text>}
      </Stack>
      {skills.length > 0 && (
        <Stack component="ul" gap={6} m={0} p={0} style={{ listStyle: "none" }}>
          {skills.map((skill) => (
            <ChosenSkill
              key={skillValueOf(skill)}
              skill={skill}
              about={listing === undefined ? "" : aboutOf(skill)}
              source={listing === undefined ? "" : sourceName(listing.sources.find((source) => source.id === skill.source))}
              onRemove={() => { onSkills(skills.filter((each) => !sameSkill(each, skill))); }}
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
            onChange={(value) => { if (value !== null) onSkills(withSkill(skills, skillOfValue(value))); }}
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
  );
};
