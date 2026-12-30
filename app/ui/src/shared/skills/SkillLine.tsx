import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Select, Stack, Text } from "@mantine/core";
import { IconDownload } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { IN_POPOVER } from "../ui/in-popover";
import { sameSkill, useSkills } from "./api";
import { skillOfValue, skillValueOf, useSkillGroups, useSourceName } from "./choices";

/** One skill in a list: its name, where it comes from and what it is for, with what can be done with it at the end. One its source no longer offers says so. */
export const SkillLine = ({ skill, size = "sm", off = false, note, children }: Readonly<{ skill: SkillRef; size?: "xs" | "sm"; /** It is listed, and not used. */ off?: boolean; note?: ReactNode; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tSkills } = useTranslation(NAMESPACES.characters);
  const listing = useSkills().data;
  const sourceName = useSourceName();
  const found = listing?.skills.find((each) => sameSkill(each, skill));
  const isMissing = listing !== undefined && found === undefined;
  return (
    <Group component="li" gap="xs" wrap="nowrap" justify="space-between" align="flex-start" data-testid="chosen-skill" data-key={skill.key} data-off={off}>
      <Stack gap={0} style={{ minWidth: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size={size} fw={600} dir="ltr" truncate {...(off ? { c: "dimmed", td: "line-through" } : {})}>{skill.key}</Text>
          <Text size="xs" c="dimmed" truncate>{listing === undefined ? "" : sourceName(listing.sources.find((source) => source.id === skill.source))}</Text>
          {isMissing && <Badge size="xs" color="orange" variant="light" style={{ flex: "none" }}>{tSkills("skills.missing")}</Badge>}
          {note}
        </Group>
        <Text size="xs" c="dimmed" lineClamp={2} dir="auto">{isMissing ? t("skills.gone") : found?.description}</Text>
      </Stack>
      {children}
    </Group>
  );
};

/** The way to one more skill: a picker of those not among `had`, and the button that imports one that is not in the list yet. */
export const AddSkill = ({ had, inPopover = false, busy, onAdd, onImport }: Readonly<{ had: readonly SkillRef[]; inPopover?: boolean; busy: boolean; onAdd: (skill: SkillRef) => void; onImport: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const groups = useSkillGroups(useSkills().data, had);
  return (
    <Group gap="xs" wrap="nowrap">
      {groups.length > 0 && (
        <Select
          // A new picker after each change, so the words that found the last skill do not stay in it.
          key={had.map(skillValueOf).join(" ")}
          size="xs"
          style={{ flex: 1, minWidth: 0 }}
          aria-label={t("skills.add")}
          placeholder={t("skills.add")}
          data={groups}
          value={null}
          disabled={busy}
          onChange={(value) => { if (value !== null) onAdd(skillOfValue(value)); }}
          nothingFoundMessage={tCommon("states.noMatch")}
          searchable
          {...(inPopover ? { comboboxProps: IN_POPOVER } : {})}
        />
      )}
      <Button size="xs" variant="light" style={{ flex: "none" }} leftSection={<IconDownload size={14} aria-hidden />} disabled={busy} onClick={onImport}>
        {t("skills.import.open")}
      </Button>
    </Group>
  );
};
