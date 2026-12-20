import type { CharacterSkill } from "@contracts/characters";
import type { SkillsResponse, SkillSummary } from "@contracts/skills";
import { SKILL_SOURCE_KINDS } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Group, Select, Stack, Switch, Text } from "@mantine/core";
import { sameSkill } from "@shared/skills/api";
import { skillOfValue, skillValueOf, useSkillGroups, useSourceName } from "@shared/skills/choices";
import { IconTrash } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { CustomizeSkill } from "./CustomizeSkill";

/** One skill of the character: what it is, whether it is in use, and why it cannot be offered when it cannot. */
const SkillRow = ({ skill, listing, onChange, onRemove }: Readonly<{
  skill: CharacterSkill;
  listing: SkillsResponse;
  onChange: (skill: CharacterSkill) => void;
  onRemove: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const sourceName = useSourceName();
  const source = listing.sources.find((candidate) => candidate.id === skill.source);
  const found: SkillSummary | undefined = listing.skills.find((candidate) => sameSkill(candidate, skill));
  // Two sources may hold skills of one name, so each control names the source too.
  const place = { key: `${skill.key} (${sourceName(source, skill.source)})` };
  const missing = source === undefined ? "skills.sourceGone" : "skills.notOffered";
  const said = found === undefined ? t(missing, { source: sourceName(source, skill.source) }) : found.description;
  return (
    <Stack gap={2} data-testid="character-skill" data-source={skill.source} data-key={skill.key}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={0} style={{ minInlineSize: 0 }}>
          <Group gap={6} wrap="nowrap">
            <Text size="sm" fw={600} dir="ltr">
              {skill.key}
            </Text>
            <Text size="xs" c="dimmed" truncate>
              {sourceName(source, skill.source)}
            </Text>
            {found === undefined && (
              <Badge color="orange" variant="light" data-testid="character-skill-missing">
                {t("skills.missing")}
              </Badge>
            )}
          </Group>
          <Text size="xs" c="dimmed" lineClamp={2}>
            {said}
          </Text>
        </Stack>
        <Group gap="xs" wrap="nowrap">
          <Switch
            checked={skill.enabled}
            onChange={(event) => { onChange({ ...skill, enabled: event.currentTarget.checked }); }}
            label={t("skills.enabled")}
            aria-label={t("skills.enabledOf", place)}
          />
          <ActionIcon variant="subtle" color="red" aria-label={t("skills.removeOf", place)} onClick={onRemove}>
            <IconTrash size={16} />
          </ActionIcon>
        </Group>
      </Group>
      {found !== undefined && source?.kind === SKILL_SOURCE_KINDS.library && (
        <CustomizeSkill
          skill={found}
          taken={listing.skills}
          onMade={(made) => { onChange({ ...skill, source: made.source, key: made.key }); }}
        />
      )}
    </Stack>
  );
};

/**
 * The character's skills: each by its source and key, switched on or off, removed, or swapped for
 * the person's own copy of a library's; and any skill a source offers, added.
 */
export const CharacterSkills = ({ skills, listing, onChange }: Readonly<{
  skills: readonly CharacterSkill[];
  listing: SkillsResponse | undefined;
  onChange: (skills: readonly CharacterSkill[]) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const groups = useSkillGroups(listing, skills);
  return (
    <Stack gap={6} data-testid="character-skills">
      <Text size="sm" fw={500}>
        {t("fields.skills")}
      </Text>
      <Text size="xs" c="dimmed">
        {t("fields.skillsHint")}
      </Text>
      {listing !== undefined &&
        skills.map((skill) => (
          <SkillRow
            key={skillValueOf(skill)}
            skill={skill}
            listing={listing}
            onChange={(next) => { onChange(skills.map((candidate) => (sameSkill(candidate, skill) ? next : candidate))); }}
            onRemove={() => { onChange(skills.filter((candidate) => !sameSkill(candidate, skill))); }}
          />
        ))}
      <Select
        // A new picker after each change, so the words that found the last skill do not stay in it.
        key={skills.map(skillValueOf).join(" ")}
        aria-label={t("skills.add")}
        placeholder={groups.length === 0 ? t("skills.noneToAdd") : t("skills.add")}
        data={groups}
        value={null}
        disabled={groups.length === 0}
        onChange={(value) => { if (value !== null) onChange([...skills, { ...skillOfValue(value), enabled: true }]); }}
        searchable
        comboboxProps={{ withinPortal: false }}
      />
    </Stack>
  );
};
