import type { Draft, DraftKind, LabelsResponse } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, MultiSelect, SegmentedControl, Select, SimpleGrid, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useActionClick } from "@shared/catalog/use-action-click";
import { labelChoices } from "@shared/labels/use-labels";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";

interface Props {
  readonly projectId: string;
  /** The draft to change; null writes a new one. */
  readonly draft: Draft | null;
  readonly drafts: readonly Draft[];
  readonly labels: LabelsResponse;
  readonly onClose: () => void;
}

const KINDS = Object.values(DRAFT_KINDS);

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
  const saving = useActionClick(DRAFT_ACTIONS.save, onClose);
  // What a draft can wait for: the others still open, and any it already waits for.
  const others = drafts.filter((other) => other.id !== draft?.id && (other.state === DRAFT_STATES.open || after.includes(other.id)));
  const save = () => { saving.send({ projectId, draftId: draft?.id ?? "", title: title.trim(), kind, body, priority, tags, after }); };
  return (
    <Dialog opened onClose={onClose} title={draft === null ? t("edit.new") : t("edit.change")} size="lg" radius="lg">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <Stack gap="md" data-testid="draft-editor">
          <Stack gap={4}>
            <SegmentedControl aria-label={t("edit.kind")} value={kind} onChange={(value) => { setKind(KINDS.find((each) => each === value) ?? DRAFT_KINDS.draft); }} data={KINDS.map((value) => ({ value, label: t(`kind.${value}`) }))} />
            <Text size="xs" c="dimmed">
              {t(`edit.kindHint.${kind}`)}
            </Text>
          </Stack>
          <TextInput label={t("edit.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} required dir="auto" data-autofocus />
          <Textarea label={t("edit.body")} description={t(`edit.bodyHint.${kind}`)} value={body} onChange={(event) => { setBody(event.currentTarget.value); }} autosize minRows={5} maxRows={16} dir="auto" />
          <SimpleGrid cols={{ base: 1, xs: 2 }} spacing="sm">
            <Select label={t("edit.priority")} placeholder={t("edit.none")} data={labelChoices(labels.priorities, [priority])} value={priority === "" ? null : priority} onChange={(value) => { setPriority(value ?? ""); }} clearable />
            <MultiSelect label={t("edit.tags")} placeholder={tags.length === 0 ? t("edit.none") : ""} data={labelChoices(labels.tags, tags)} value={tags} onChange={setTags} clearable searchable />
          </SimpleGrid>
          {others.length > 0 && (
            <MultiSelect label={t("edit.after")} description={t("edit.afterHint")} placeholder={after.length === 0 ? t("edit.none") : ""} data={others.map((other) => ({ value: other.id, label: other.title }))} value={after} onChange={setAfter} clearable searchable />
          )}
          {saving.problem !== null && (
            <Alert color="red" variant="light" role="alert">
              {saving.problem}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onClose} disabled={saving.pending}>
              {tCommon("actions.cancel")}
            </Button>
            <Button type="submit" loading={saving.pending} disabled={title.trim() === ""}>
              {t("edit.save")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Dialog>
  );
};
