import type { SkillSummary } from "@contracts/skills";
import { PERSONAL_SKILL_SOURCE } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, TextInput } from "@mantine/core";
import { customizeSkill, refreshSkills } from "@shared/skills/api";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCall } from "./use-call";

/** The skill's own key when none of the person's own skills has it, else the first free one after it. */
const freeKey = (key: string, taken: readonly SkillSummary[]): string => {
  const used = new Set(taken.filter((skill) => skill.source === PERSONAL_SKILL_SOURCE).map((skill) => skill.key));
  if (!used.has(key)) return key;
  let n = 2;
  while (used.has(`${key}-${String(n)}`)) n += 1;
  return `${key}-${String(n)}`;
};

/** Copy a skill as one of the person's own under a key they choose; the skill's source is left as it is. */
export const CustomizeSkill = ({ skill, taken, onMade }: Readonly<{
  skill: SkillSummary;
  taken: readonly SkillSummary[];
  onMade: (made: SkillSummary) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const queryClient = useQueryClient();
  const call = useCall("skill.customize");
  const [key, setKey] = useState<string | null>(null);
  const place = { key: skill.key };
  if (key === null) {
    return (
      <Button size="compact-xs" variant="subtle" style={{ alignSelf: "flex-start" }} aria-label={t("skills.customizeOf", place)} onClick={() => { setKey(freeKey(skill.key, taken)); }}>
        {t("skills.customize")}
      </Button>
    );
  }
  const make = () => {
    void call.run(async () => {
      const made = await customizeSkill({ source: skill.source, key: skill.key, as: key.trim() });
      await refreshSkills(queryClient);
      onMade(made.skill);
      setKey(null);
    });
  };
  return (
    <Stack gap={4} data-testid="customize-skill">
      <Group gap="xs" align="flex-end" wrap="nowrap">
        <TextInput label={t("skills.copyKey")} description={t("skills.copyHint")} inputWrapperOrder={["label", "input", "description", "error"]} value={key} onChange={(event) => { setKey(event.currentTarget.value); }} dir="ltr" style={{ flex: 1 }} />
        <Button size="xs" loading={call.pending} onClick={make} aria-label={t("skills.makeCopyOf", place)}>
          {t("skills.makeCopy")}
        </Button>
        <Button size="xs" variant="default" onClick={() => { setKey(null); call.clear(); }}>
          {t("form.cancel")}
        </Button>
      </Group>
      {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
    </Stack>
  );
};
