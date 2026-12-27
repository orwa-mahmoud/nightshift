import type { Draft, DraftKind, LabelsResponse } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, MultiSelect, SegmentedControl, Select, SimpleGrid, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useLabelWords } from "@shared/labels/use-label-words";
import { labelChoices } from "@shared/labels/use-labels";
import { withSaved } from "@shared/ui/choices";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";
import { plainWords } from "@shared/markdown/parse";

interface Props {
  readonly projectId: string;
  /** The draft to change; null writes a new one. */
  readonly draft: Draft | null;
  readonly drafts: readonly Draft[];
  readonly labels: LabelsResponse;
  readonly onClose: () => void;
}

const KINDS = Object.values(DRAFT_KINDS);

/** Whether `draft` waits for the draft `id`, at once or through others, so `id` cannot wait for it in turn. */
const isAfter = (draft: Draft, id: string, drafts: readonly Draft[], seen: readonly string[] = []): boolean =>
  draft.after.includes(id) ||
  drafts.some((other) => draft.after.includes(other.id) && !seen.includes(other.id) && isAfter(other, id, drafts, [...seen, draft.id]));

type Fields = Readonly<Record<"title" | "kind" | "body" | "priority" | "tags" | "after", string | readonly string[]>>;

/** The fields of `now` that are not as they were `before`. */
const changedSince = (before: Fields, now: Fields): Partial<Fields> =>
  Object.fromEntries(Object.entries(now).filter(([name, value]) => String(value) !== String(before[name as keyof Fields])));

/** Writes a draft or an idea, or changes one: what it is, what it holds, how urgent it is and what it waits for. */
export const DraftEditor = ({ projectId, draft, drafts, labels, onClose }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const [kind, setKind] = useState<DraftKind>(draft?.kind ?? DRAFT_KINDS.draft);
  const [title, setTitle] = useState(draft?.title ?? "");
  const [body, setBody] = useState(draft?.body ?? "");
  const [priority, setPriority] = useState(draft?.priority ?? "");
  const [tags, setTags] = useState<string[]>([...(draft?.tags ?? [])]);
  const [after, setAfter] = useState<string[]>([...(draft?.after ?? [])]);
  const [tried, setTried] = useState(false);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  const saving = useActionClick(DRAFT_ACTIONS.save, done);
  const labelWords = useLabelWords(projectId);
  const clearButton = useClearButtons();
  const fields: Fields = { title: title.trim(), kind, body, priority, tags, after };
  const [opened] = useState(fields);
  const changed = changedSince(opened, fields);
  const isTyped = Object.keys(changed).length > 0;
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  const waited = draft?.after ?? [];
  // What a draft can wait for: the others still open that do not wait for it, and any it already waits for.
  const others = drafts.filter((other) => other.id !== draft?.id && (waited.includes(other.id) || (other.state === DRAFT_STATES.open && (draft === null || !isAfter(other, draft.id, drafts)))));
  const choices = withSaved(others.map((other) => ({ value: other.id, label: plainWords(other.title) })), waited, () => t("edit.afterGone"));
  const titleNeeded = title.trim() === "";
  const save = () => {
    setTried(true);
    if (titleNeeded || saving.pending) return;
    // Only what the person changed goes out, so what somebody else changed meanwhile stays.
    saving.send(draft === null ? { projectId, draftId: "", ...fields } : { projectId, draftId: draft.id, ...changed });
  };
  return (
    <>
      <Dialog opened onClose={close} title={draft === null ? t("edit.new") : t("edit.change")} size="lg" radius="lg">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
          noValidate
        >
          <Stack gap="md" data-testid="draft-editor">
            <Stack gap={4}>
              <SegmentedControl aria-label={t("edit.kind")} value={kind} onChange={(value) => { setKind(KINDS.find((each) => each === value) ?? DRAFT_KINDS.draft); }} data={KINDS.map((value) => ({ value, label: t(`kind.${value}`) }))} />
              <Text size="xs" c="dimmed">
                {t(`edit.kindHint.${kind}`)}
              </Text>
            </Stack>
            <TextInput label={t("edit.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} readOnly={saving.pending} error={tried && titleNeeded ? t("edit.titleNeeded") : undefined} required dir="auto" data-autofocus />
            <Textarea label={t("edit.body")} description={t(`edit.bodyHint.${kind}`)} value={body} onChange={(event) => { setBody(event.currentTarget.value); }} readOnly={saving.pending} autosize minRows={5} maxRows={16} dir="auto" />
            <SimpleGrid cols={{ base: 1, xs: 2 }} spacing="sm">
              <Select label={t("edit.priority")} placeholder={t("edit.none")} data={labelChoices(labels.priorities, [priority])} value={priority === "" ? null : priority} onChange={(value) => { setPriority(value ?? ""); }} nothingFoundMessage={labelWords("priorities")} clearable clearButtonProps={clearButton(t("edit.priority"))} />
              <MultiSelect label={t("edit.tags")} placeholder={tags.length === 0 ? t("edit.none") : ""} data={labelChoices(labels.tags, tags)} value={tags} onChange={setTags} nothingFoundMessage={labelWords("tags")} clearable clearButtonProps={clearButton(t("edit.tags"))} searchable />
            </SimpleGrid>
            {choices.length > 0 && (
              <MultiSelect label={t("edit.after")} description={t("edit.afterHint")} placeholder={after.length === 0 ? t("edit.none") : ""} data={choices} value={after} onChange={setAfter} nothingFoundMessage={tCommon("states.noMatch")} clearable clearButtonProps={clearButton(t("edit.after"))} searchable />
            )}
            <DialogFooter
              note={
                <>
                  {saving.problem !== null && (
                    <Alert color="red" variant="light" role="alert">
                      {saving.problem}
                    </Alert>
                  )}
                </>
              }
            >
              <Button variant="default" onClick={close} disabled={saving.pending}>
                {tCommon("actions.cancel")}
              </Button>
              <Button type="submit" loading={saving.pending}>
                {t("edit.save")}
              </Button>
            </DialogFooter>
          </Stack>
        </form>
      </Dialog>
      {question}
    </>
  );
};
