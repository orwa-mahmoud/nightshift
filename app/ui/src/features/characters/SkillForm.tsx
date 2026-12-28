import type { Skill, SkillSummary } from "@contracts/skills";
import { PERSONAL_SKILL_SOURCE, SKILL_DESCRIPTION_MAX, SKILL_KEY_MAX } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { changeSkill, createSkill, refreshSkills, useSkill } from "@shared/skills/api";
import { useWhileShown } from "@shared/hooks/use-while-shown";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { CustomizeSkill } from "./CustomizeSkill";
import { keyProblem } from "./skill-key";
import { useCall } from "./use-call";

/** What the skill form is open for: a new skill of the person's own, or one skill to read or change. */
export type SkillEditing = { readonly kind: "new" } | { readonly kind: "open"; readonly skill: SkillSummary };

/** The fields of a skill of the person's own: its key while it is new, its description and its instructions. */
const OwnSkillFields = ({ initial, creating, taken, onTyped, onDone, onCancel }: Readonly<{
  initial: Pick<Skill, "key" | "description" | "instructions">;
  creating: boolean;
  taken: readonly SkillSummary[];
  onTyped: (typed: boolean) => void;
  onDone: (skill: Skill) => void;
  onCancel: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const queryClient = useQueryClient();
  const call = useCall(creating ? "skill.create" : "skill.change");
  const [start] = useState(initial);
  const [draft, setDraft] = useState(start);
  const wrongKey = creating ? keyProblem(draft.key, taken) : null;
  const [tried, setTried] = useState(false);
  const descriptionOk = draft.description.trim() !== "" && draft.description.length <= SKILL_DESCRIPTION_MAX;
  const isTyped = draft.key !== start.key || draft.description !== start.description || draft.instructions !== start.instructions;
  useEffect(() => { onTyped(isTyped); }, [onTyped, isTyped]);
  const finish = useWhileShown(onDone);
  const save = () => {
    setTried(true);
    if (wrongKey !== null || !descriptionOk) return;
    void call.run(async () => {
      const done = creating
        ? await createSkill({ key: draft.key, description: draft.description.trim(), instructions: draft.instructions })
        : await changeSkill(
            { source: PERSONAL_SKILL_SOURCE, key: draft.key },
            // Only what the person wrote: an agent may have changed the rest meanwhile.
            { ...(draft.description === start.description ? {} : { description: draft.description.trim() }), ...(draft.instructions === start.instructions ? {} : { instructions: draft.instructions }) },
          );
      await refreshSkills(queryClient);
      finish(done.skill);
    });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate data-testid="skill-form">
      <Stack gap="sm">
        <TextInput
          label={t("skills.key")}
          description={creating ? t("skills.keyHint", { max: SKILL_KEY_MAX }) : t("skills.keyFixed")}
          inputWrapperOrder={["label", "input", "description", "error"]}
          value={draft.key}
          onChange={(event) => { setDraft({ ...draft, key: event.currentTarget.value }); }}
          readOnly={!creating || call.pending}
          error={tried && !call.pending && wrongKey !== null ? t(`skills.${wrongKey}`, { max: SKILL_KEY_MAX }) : undefined}
          required
          dir="ltr"
          {...(creating ? { "data-autofocus": true } : {})}
        />
        <TextInput
          label={t("skills.description")}
          description={t("skills.descriptionHint", { max: SKILL_DESCRIPTION_MAX })}
          inputWrapperOrder={["label", "input", "description", "error"]}
          value={draft.description}
          onChange={(event) => { setDraft({ ...draft, description: event.currentTarget.value }); }}
          readOnly={call.pending}
          error={tried && !descriptionOk ? t("skills.descriptionNeeded") : undefined}
          maxLength={SKILL_DESCRIPTION_MAX}
          required
          dir="auto"
        />
        <Textarea label={t("skills.instructions")} description={t("skills.instructionsHint")} value={draft.instructions} onChange={(event) => { setDraft({ ...draft, instructions: event.currentTarget.value }); }} readOnly={call.pending} dir="auto" autosize minRows={8} maxRows={24} />
        <DialogFooter note={call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}>
          <Button variant="default" onClick={onCancel} disabled={call.pending}>
            {t("form.cancel")}
          </Button>
          <Button type="submit" loading={call.pending}>
            {creating ? t("skills.create") : t("form.save")}
          </Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};

/** A skill from a library, read as it is there: it is never changed in place, and can be copied as the person's own. */
const LibrarySkill = ({ skill, taken, onCopied }: Readonly<{ skill: Skill; taken: readonly SkillSummary[]; onCopied: (made: SkillSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return (
    <Stack gap="sm" data-testid="library-skill">
      <Text size="sm" dir="auto">{skill.description}</Text>
      <PathText path={skill.folder} size="xs" c="dimmed" />
      <Textarea label={t("skills.instructions")} description={t("skills.libraryReadOnly")} value={skill.instructions} readOnly dir="auto" autosize minRows={8} maxRows={24} />
      <CustomizeSkill skill={skill} taken={taken} onMade={onCopied} />
    </Stack>
  );
};

interface Props {
  readonly taken: readonly SkillSummary[];
  readonly onOpen: (skill: SkillSummary) => void;
  /** Told whether the form holds anything not saved. */
  readonly onTyped: (typed: boolean) => void;
  /** Called once the skill is saved. */
  readonly onDone: () => void;
  readonly onCancel: () => void;
}

/** One skill opened: its instructions read on their own, editable when it is the person's own. */
const OpenSkill = ({ skill, taken, onOpen, onTyped, onDone, onCancel }: Readonly<Props & { skill: SkillSummary }>) => {
  const read = useSkill(skill);
  // The form starts from the skill as it is now, and a later read never writes over what is typed since.
  const found = read.isFetchedAfterMount ? read.data?.skill : undefined;
  return (
    <QueryState isPending={read.isFetching} error={read.error} hasData={found !== undefined} onRetry={() => void read.refetch()}>
      {found !== undefined &&
        (found.source === PERSONAL_SKILL_SOURCE ? (
          <OwnSkillFields initial={found} creating={false} taken={taken} onTyped={onTyped} onDone={onDone} onCancel={onCancel} />
        ) : (
          <LibrarySkill skill={found} taken={taken} onCopied={onOpen} />
        ))}
    </QueryState>
  );
};

/** A new skill of the person's own, or one skill opened to read or change. */
export const SkillForm = ({ editing, ...form }: Readonly<Props & { editing: SkillEditing }>) =>
  editing.kind === "new" ? (
    <OwnSkillFields initial={{ key: "", description: "", instructions: "" }} creating taken={form.taken} onTyped={form.onTyped} onDone={form.onDone} onCancel={form.onCancel} />
  ) : (
    <OpenSkill key={`${editing.skill.source}/${editing.skill.key}`} skill={editing.skill} {...form} />
  );
