import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Chip, Group, Select } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { ChosenSkills } from "@shared/skills/ChosenSkills";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { withSkill } from "@shared/skills/api";
import { withSaved } from "@shared/ui/choices";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { brainstormOf, brainstormWords, EVIDENCE_ANSWERS, EVIDENCE_CHECKS, type EvidenceAnswer, evidenceOf, evidenceWords, REVIEW_KEYS, reviewOf, reviewWords, skillsOf, skillsWords, WAYS_TO_BRAINSTORM } from "./plan-room";

interface FieldProps {
  readonly label: string;
  /** What the profile writes now; empty while it does not answer. */
  readonly said: string;
  readonly busy: boolean;
  readonly onSay: (said: string) => void;
}

const WIDTH = 280;
/** The chip that answers with no way at all. */
const NO_WAY = "none";

/** The skills the plan's shift works with, chosen from the person's own and their libraries, or imported. */
export const SkillsField = ({ label, said, busy, onSay }: Readonly<FieldProps>) => {
  const [importing, setImporting] = useState(false);
  const skills = skillsOf(said);
  return (
    <>
      <ChosenSkills bare title={label} skills={skills} busy={busy} onSkills={(next) => { onSay(skillsWords(next)); }} onImport={() => { setImporting(true); }} />
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { onSay(skillsWords(withSkill(skills, skill))); }} />
    </>
  );
};

/** How the plan room brainstorms: any of its ways, or none. */
export const BrainstormField = ({ label, said, busy, onSay }: Readonly<FieldProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const ways = brainstormOf(said);
  const shown = ways === null || ways.length > 0 ? [...(ways ?? [])] : [NO_WAY];
  const pick = (next: readonly string[]) => {
    // None stands alone: choosing it lets the ways go, and choosing a way lets it go.
    onSay(brainstormWords(next.includes(NO_WAY) && !shown.includes(NO_WAY) ? [] : next));
  };
  return (
    <Chip.Group multiple value={shown} onChange={pick}>
      <Group gap={6} role="group" aria-label={label}>
        {WAYS_TO_BRAINSTORM.map((way) => <Chip key={way} value={way} size="xs" disabled={busy}>{t(`profiles.brainstorm.${way}`)}</Chip>)}
        <Chip value={NO_WAY} size="xs" disabled={busy}>{t("profiles.brainstorm.none")}</Chip>
      </Group>
    </Chip.Group>
  );
};

/** Whether items get evidence lines, and what a file that is missing does. */
export const EvidenceField = ({ label, said, busy, onSay }: Readonly<FieldProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const now = evidenceOf(said);
  const clearCheck = useClearButton({ "aria-label": t("profiles.evidence.missing") });
  const answers: readonly EvidenceAnswer[] = Object.values(EVIDENCE_ANSWERS);
  return (
    <Group gap="xs" align="flex-start">
      <Select
        aria-label={label}
        size="xs"
        w={WIDTH}
        data={answers.map((answer) => ({ value: answer, label: t(`profiles.evidence.${answer}`) }))}
        value={now?.answer ?? null}
        placeholder={t("profiles.choose")}
        onChange={(value) => { const answer = answers.find((each) => each === value); if (answer !== undefined) onSay(evidenceWords({ answer, check: null })); }}
        allowDeselect={false}
        disabled={busy}
      />
      {now?.answer === EVIDENCE_ANSWERS.lines && (
        <Select
          aria-label={t("profiles.evidence.missing")}
          size="xs"
          w={WIDTH}
          data={EVIDENCE_CHECKS.map((check) => ({ value: check, label: t(`profiles.evidence.check.${check}`) }))}
          value={now.check}
          placeholder={t("profiles.evidence.asProject")}
          onChange={(value) => { onSay(evidenceWords({ ...now, check: EVIDENCE_CHECKS.find((each) => each === value) ?? null })); }}
          clearable
          clearButtonProps={clearCheck}
          allowDeselect={false}
          disabled={busy}
        />
      )}
    </Group>
  );
};

/** Whether each item is reviewed before it is ticked, when, and by whom. */
export const ReviewField = ({ label, said, busy, onSay }: Readonly<FieldProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const now = reviewOf(said);
  const who = now?.who ?? null;
  const choices = useModelChoices({ connections: true, role: MODEL_ROLES.reviewer, keep: [who] });
  const clearWho = useClearButton({ "aria-label": t("profiles.review.who") });
  return (
    <Group gap="xs" align="flex-start">
      <Select
        aria-label={label}
        size="xs"
        w={WIDTH}
        data={REVIEW_KEYS.map((key) => ({ value: key, label: t(`profiles.review.${key}`) }))}
        value={now?.answer ?? null}
        placeholder={t("profiles.choose")}
        onChange={(value) => { const answer = REVIEW_KEYS.find((key) => key === value); if (answer !== undefined) onSay(reviewWords({ answer, who })); }}
        allowDeselect={false}
        disabled={busy}
      />
      {now !== null && now.answer !== "none" && (
        <Select
          aria-label={t("profiles.review.who")}
          size="xs"
          w={WIDTH}
          data={withSaved(choices, [who], (value) => value)}
          value={who}
          placeholder={t("profiles.review.anyone")}
          onChange={(value) => { onSay(reviewWords({ ...now, who: value })); }}
          clearable
          clearButtonProps={clearWho}
          allowDeselect={false}
          disabled={busy}
          searchable
        />
      )}
    </Group>
  );
};

/** What each answer of a profile says in the person's words. */
export const usePlanRoomWords = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  return {
    skills: (said: string): readonly string[] => skillsOf(said).map(({ key }) => key),
    brainstorming: (said: string): readonly string[] => {
      const ways = brainstormOf(said) ?? [];
      return ways.length === 0 ? [t("profiles.brainstorm.none")] : ways.map((way) => t(`profiles.brainstorm.${way}`));
    },
    evidence: (said: string): readonly string[] => {
      const now = evidenceOf(said);
      if (now === null) return [];
      return [t(`profiles.evidence.${now.answer}`), ...(now.check === null ? [] : [t(`profiles.evidence.check.${now.check}`)])];
    },
    review: (said: string): readonly string[] => {
      const now = reviewOf(said);
      return [...(now?.answer == null ? [] : [t(`profiles.review.${now.answer}`)]), ...(now?.who == null ? [] : [now.who])];
    },
  };
};
