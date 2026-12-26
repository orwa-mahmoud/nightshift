import type { AgentInfo } from "@contracts/agents";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { enumOf, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { BRAINSTORM, hasSkill, type Planning, withSkill } from "@shared/planning/planning";
import { PlanningFields } from "@shared/planning/PlanningFields";
import { sameSkill, useSkills } from "@shared/skills/api";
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

/** What is chosen, each in a word: working the idea out first, the plan mode, and every other skill by its name. */
const useChosenWords = ({ planMode, skills }: Planning): readonly string[] => {
  const { t } = useTranslation(NAMESPACES.chat);
  return [
    ...(hasSkill(skills, BRAINSTORM) ? [t("planning.brainstorm.short")] : []),
    ...(planMode ? [t("planning.planMode.short")] : []),
    ...skills.filter((skill) => !sameSkill(skill, BRAINSTORM)).map(({ key }) => key),
  ];
};

/**
 * How a planning conversation is worked: its sign says what is chosen and opens the choices. The
 * agent enters or leaves its plan mode at once, and hears of the skills with the next message.
 */
export const PlanningMenu = ({ sessionId, planning, agent, busy, onPlanMode, onSkills }: Readonly<{
  sessionId: string | null;
  planning: Planning;
  agent: AgentInfo | null;
  busy: boolean;
  onPlanMode: (on: boolean) => void;
  /** Settles once the choice is kept; false when it was not. */
  onSkills: (skills: readonly SkillRef[]) => Promise<boolean>;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [opened, setOpened] = useState(false);
  const [importing, setImporting] = useState(false);
  const chosen = useChosenWords(planning);
  const listing = useSkills().data;
  const known = (listing?.skills ?? []).map(nameOf);

  useAction(
    () => ({
      descriptor: {
        key: "chat.skills",
        kind: ACTION_KINDS.write,
        description: "Choose the skills the open planning conversation works with, all of them: one left out is taken off. nightshift/brainstorm works the idea out with the person first. Its agent hears of them with the next message.",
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
        const skills = (listing?.skills ?? []).filter((skill) => named.includes(nameOf(skill)));
        if (!(await onSkills(skills))) throw new Error("the skills were not kept; the conversation says why");
        return { skills: skills.map(nameOf) };
      },
    }),
    [sessionId, known.join("|"), onSkills],
  );

  const Icon = chosen.length === 0 ? IconBulb : IconBulbFilled;
  return (
    <>
      <ChoiceMenu
        sign={<Icon size={ICON} aria-hidden style={{ flex: "none", ...(chosen.length === 0 ? {} : { color: "var(--mantine-primary-color-filled)" }) }} />}
        says={t("planning.label", { now: chosen.length === 0 ? t("planning.plain") : chosen.join(", ") })}
        width={WIDTH}
        testId="chat-planning"
        opened={opened}
        onChange={setOpened}
      >
        <Stack gap="sm">
          <Text size="sm" fw={600}>{t("planning.title")}</Text>
          <PlanningFields
            planning={planning}
            agent={agent}
            busy={busy}
            onPlanMode={onPlanMode}
            onSkills={(skills) => { void onSkills(skills); }}
            // The window stands over the menu, which would hold the focus.
            onImport={() => { setOpened(false); setImporting(true); }}
            inPopover
          />
          <Text size="xs" c="dimmed">{t("planning.when")}</Text>
        </Stack>
      </ChoiceMenu>
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { void onSkills(withSkill(planning.skills, skill, true)); }} />
    </>
  );
};
