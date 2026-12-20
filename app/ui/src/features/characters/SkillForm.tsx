import type { Skill, SkillSummary } from "@contracts/skills";
import { PERSONAL_SKILL_SOURCE, SKILL_DESCRIPTION_MAX, SKILL_KEY_MAX, SKILL_KEY_PATTERN } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { changeSkill, createSkill, refreshSkills, useSkill } from "@shared/skills/api";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { CustomizeSkill } from "./CustomizeSkill";
import { useCall } from "./use-call";

/** What the skill form is open for: a new skill of the person's own, or one skill to read or change. */
export type SkillEditing = { readonly kind: "new" } | { readonly kind: "open"; readonly skill: SkillSummary };

/** The fields of a skill of the person's own: its key while it is new, its description and its instructions. */
const OwnSkillFields = ({ initial, creating, onDone, onCancel }: Readonly<{
  initial: Pick<Skill, "key" | "description" | "instructions">;
  creating: boolean;
  onDone: (skill: Skill) => void;
  onCancel: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const queryClient = useQueryClient();
  const call = useCall(creating ? "skill.create" : "skill.change");
  const [draft, setDraft] = useState(initial);
  const keyOk = SKILL_KEY_PATTERN.test(draft.key) && draft.key.length <= SKILL_KEY_MAX;
  const [tried, setTried] = useState(false);
  const descriptionOk = draft.description.trim() !== "" && draft.description.length <= SKILL_DESCRIPTION_MAX;
  const save = () => {
    setTried(true);
    if (!keyOk || !descriptionOk) return;
    void call.run(async () => {
      const done = creating
        ? await createSkill({ key: draft.key, description: draft.description.trim(), instructions: draft.instructions })
        : await changeSkill({ source: PERSONAL_SKILL_SOURCE, key: draft.key }, { description: draft.description.trim(), instructions: draft.instructions });
      await refreshSkills(queryClient);
      onDone(done.skill);
    });
  };
  return (
    <Stack gap="sm" data-testid="skill-form">
      <TextInput
        label={t("skills.key")}
        description={creating ? t("skills.keyHint") : t("skills.keyFixed")}
        inputWrapperOrder={["label", "input", "description", "error"]}
        value={draft.key}
        onChange={(event) => { setDraft({ ...draft, key: event.currentTarget.value }); }}
        readOnly={!creating}
        error={tried && !keyOk ? t("skills.keyNeeded") : undefined}
        required
        dir="ltr"
      />
      <TextInput
        label={t("skills.description")}
        description={t("skills.descriptionHint")}
        inputWrapperOrder={["label", "input", "description", "error"]}
        value={draft.description}
        onChange={(event) => { setDraft({ ...draft, description: event.currentTarget.value }); }}
        error={tried && !descriptionOk ? t("skills.descriptionNeeded") : undefined}
        maxLength={SKILL_DESCRIPTION_MAX}
        required
      />
      <Textarea label={t("skills.instructions")} description={t("skills.instructionsHint")} value={draft.instructions} onChange={(event) => { setDraft({ ...draft, instructions: event.currentTarget.value }); }} autosize minRows={8} maxRows={24} />
      {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      <Group justify="flex-end" gap="xs">
        <Button variant="default" onClick={onCancel}>
          {t("form.cancel")}
        </Button>
        <Button onClick={save} loading={call.pending}>
          {creating ? t("skills.create") : t("form.save")}
        </Button>
      </Group>
    </Stack>
  );
};

/** A skill from a library, read as it is there: it is never changed in place, and can be copied as the person's own. */
const LibrarySkill = ({ skill, taken, onCopied }: Readonly<{ skill: Skill; taken: readonly SkillSummary[]; onCopied: (made: SkillSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return (
    <Stack gap="sm" data-testid="library-skill">
      <Text size="sm">{skill.description}</Text>
      <Text size="xs" c="dimmed" dir="ltr">
        {skill.folder}
      </Text>
      <Textarea label={t("skills.instructions")} description={t("skills.libraryReadOnly")} value={skill.instructions} readOnly autosize minRows={8} maxRows={24} />
      <CustomizeSkill skill={skill} taken={taken} onMade={onCopied} />
    </Stack>
  );
};

/** One skill opened: its instructions read on their own, editable when it is the person's own. */
const OpenSkill = ({ skill, taken, onOpen, onClose }: Readonly<{ skill: SkillSummary; taken: readonly SkillSummary[]; onOpen: (skill: SkillSummary) => void; onClose: () => void }>) => {
  const read = useSkill(skill);
  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
      {read.data !== undefined &&
        (read.data.skill.source === PERSONAL_SKILL_SOURCE ? (
          <OwnSkillFields key={read.dataUpdatedAt} initial={read.data.skill} creating={false} onDone={onClose} onCancel={onClose} />
        ) : (
          <LibrarySkill skill={read.data.skill} taken={taken} onCopied={onOpen} />
        ))}
    </QueryState>
  );
};

/** A new skill of the person's own, or one skill opened to read or change. */
export const SkillForm = ({ editing, taken, onOpen, onClose }: Readonly<{ editing: SkillEditing; taken: readonly SkillSummary[]; onOpen: (skill: SkillSummary) => void; onClose: () => void }>) =>
  editing.kind === "new" ? (
    <OwnSkillFields initial={{ key: "", description: "", instructions: "" }} creating onDone={onClose} onCancel={onClose} />
  ) : (
    <OpenSkill skill={editing.skill} taken={taken} onOpen={onOpen} onClose={onClose} />
  );
