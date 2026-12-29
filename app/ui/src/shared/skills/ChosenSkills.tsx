import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Stack, Text } from "@mantine/core";
import { IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { sameSkill, withSkill } from "./api";
import { skillValueOf } from "./choices";
import { AddSkill, SkillLine } from "./SkillLine";

/** The skills of one conversation, or of what it is told they are for, for the person to choose, with the way to import one that is not in the list yet. */
export const ChosenSkills = ({ skills, title, about, bare = false, onSkills, onImport, inPopover = false, busy = false }: Readonly<{
  skills: readonly SkillRef[];
  /** What the skills are asked for, when it is not the conversation, and what a line under it says. */
  title?: string;
  about?: string;
  /** The part it stands in shows `title` already, so it names the group alone. */
  bare?: boolean;
  onSkills: (skills: readonly SkillRef[]) => void;
  onImport: () => void;
  inPopover?: boolean;
  /** A choice is on its way. */
  busy?: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Stack gap={6} role="group" aria-label={title ?? t("skills.title")} data-testid="chosen-skills">
      {!bare && (
        <Stack gap={0}>
          <Text size="sm" fw={500}>{title ?? t("skills.title")}</Text>
          {about !== undefined && <Text size="xs" c="dimmed">{about}</Text>}
        </Stack>
      )}
      {skills.length > 0 && (
        <Stack component="ul" gap={6} m={0} p={0} style={{ listStyle: "none" }}>
          {skills.map((skill) => (
            <SkillLine key={skillValueOf(skill)} skill={skill} size="xs">
              <ActionIcon size="sm" variant="subtle" color="gray" aria-label={t("skills.takeOff", { key: skill.key })} onClick={() => { onSkills(skills.filter((each) => !sameSkill(each, skill))); }}>
                <IconX size={14} />
              </ActionIcon>
            </SkillLine>
          ))}
        </Stack>
      )}
      <AddSkill had={skills} inPopover={inPopover} busy={busy} onAdd={(skill) => { onSkills(withSkill(skills, skill)); }} onImport={onImport} />
    </Stack>
  );
};
