import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { enumOf, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useSkills, withSkill } from "@shared/skills/api";
import { ChosenSkills } from "@shared/skills/ChosenSkills";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { IconBulb, IconBulbFilled } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ChoiceMenu } from "./ChoiceMenu";
import { onSession } from "./on-session";

const WIDTH = 340;
const ICON = 18;

/** A skill as an agent names it: its source and its key. */
const nameOf = ({ source, key }: SkillRef): string => `${source}/${key}`;

/**
 * The skills a conversation works with: its sign says which are chosen and opens the choice. The
 * agent hears of them with the next message.
 */
export const SkillsMenu = ({ sessionId, skills, busy, onSkills }: Readonly<{
  sessionId: string | null;
  skills: readonly SkillRef[];
  busy: boolean;
  /** Settles once the choice is kept; false when it was not. */
  onSkills: (skills: readonly SkillRef[]) => Promise<boolean>;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [opened, setOpened] = useState(false);
  const [importing, setImporting] = useState(false);
  const listing = useSkills().data;
  const known = (listing?.skills ?? []).map(nameOf);

  useAction(
    () => ({
      descriptor: {
        key: "chat.skills",
        kind: ACTION_KINDS.write,
        description: "Choose the skills the open planning conversation works with, all of them: one left out is taken off. Its agent hears of them with the next message.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { skills: { type: "array", items: { type: "string", enum: enumOf(known) }, description: "Each skill as its source and its key, joined by a slash; empty for none." } },
          required: ["skills"],
          additionalProperties: false,
        },
        ...onSession(sessionId),
      },
      isAvailable: () => sessionId !== null && known.length > 0,
      run: async (args) => {
        const named = textListArgument(args.skills, "skills");
        const chosen = (listing?.skills ?? []).filter((skill) => named.includes(nameOf(skill)));
        if (!(await onSkills(chosen))) throw new Error("the skills were not kept; the conversation says why");
        return { skills: chosen.map(nameOf) };
      },
    }),
    [sessionId, known.join("|"), onSkills],
  );

  const Icon = skills.length === 0 ? IconBulb : IconBulbFilled;
  return (
    <>
      <ChoiceMenu
        sign={<Icon size={ICON} aria-hidden style={{ flex: "none", ...(skills.length === 0 ? {} : { color: "var(--mantine-primary-color-filled)" }) }} />}
        says={t("skills.label", { now: skills.length === 0 ? t("skills.none") : skills.map(({ key }) => key).join(", ") })}
        width={WIDTH}
        testId="chat-skills"
        opened={opened}
        onChange={setOpened}
      >
        <Stack gap="sm">
          <ChosenSkills
            skills={skills}
            busy={busy}
            onSkills={(chosen) => { void onSkills(chosen); }}
            // The window stands over the menu, which would hold the focus.
            onImport={() => { setOpened(false); setImporting(true); }}
            inPopover
          />
          <Text size="xs" c="dimmed">{t("skills.when")}</Text>
        </Stack>
      </ChoiceMenu>
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { void onSkills(withSkill(skills, skill)); }} />
    </>
  );
};
