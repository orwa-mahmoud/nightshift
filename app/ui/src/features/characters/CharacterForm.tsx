import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Group, Select, Stack, TagsInput, Text, Textarea, TextInput } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { useEfforts } from "@shared/agents/use-efforts";
import { IconPlus, IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { CharacterDraft, SeatRow } from "./draft";

/** One preferred seat: any agent, connection and model the app knows, and its effort. */
const SeatFields = ({ row, number, onChange, onRemove }: Readonly<{ row: SeatRow; number: number; onChange: (row: SeatRow) => void; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const choices = useModelChoices({ connections: true, needs: "chat", role: MODEL_ROLES.chat, keep: [row.choice] });
  const { efforts, applies } = useEfforts(row.choice);
  const place = { number: String(number) };
  return (
    <Group align="flex-end" gap="xs" wrap="nowrap" data-testid="character-seat">
      <Select
        label={t("fields.seat")}
        aria-label={t("fields.seatOf", place)}
        data={choices}
        value={row.choice}
        onChange={(choice) => { onChange({ ...row, choice, effort: null }); }}
        searchable
        comboboxProps={{ withinPortal: false }}
        style={{ flex: 2, minInlineSize: 0 }}
      />
      <Select
        label={t("fields.effort")}
        aria-label={t("fields.effortOf", place)}
        placeholder={t("fields.defaultEffort")}
        data={efforts}
        value={row.effort}
        onChange={(effort) => { onChange({ ...row, effort }); }}
        disabled={!applies || row.choice === null}
        clearable
        comboboxProps={{ withinPortal: false }}
        style={{ flex: 1, minInlineSize: 0 }}
      />
      <ActionIcon variant="subtle" color="red" aria-label={t("fields.removeSeat", place)} onClick={onRemove} mb={4}>
        <IconTrash size={16} />
      </ActionIcon>
    </Group>
  );
};

/** Every field of a character, for a new one or a change; saving sends what the caller makes of the draft. */
export const CharacterForm = ({ initial, creating, busy, onSave, onCancel }: Readonly<{
  initial: CharacterDraft;
  creating: boolean;
  busy: boolean;
  onSave: (draft: CharacterDraft) => void;
  onCancel: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const [draft, setDraft] = useState(initial);
  const [nextKey, setNextKey] = useState(initial.seats.length);
  const [missingName, setMissingName] = useState(false);
  const set = <K extends keyof CharacterDraft>(field: K, value: CharacterDraft[K]) => { setDraft((current) => ({ ...current, [field]: value })); };
  const save = () => {
    if (draft.name.trim() === "") {
      setMissingName(true);
      return;
    }
    onSave(draft);
  };
  return (
    <Stack gap="sm" data-testid="character-form">
      <Group align="flex-start" gap="xs" wrap="nowrap">
        <TextInput
          label={t("fields.name")}
          value={draft.name}
          onChange={(event) => { setMissingName(false); set("name", event.currentTarget.value); }}
          error={missingName ? t("form.nameNeeded") : undefined}
          required
          style={{ flex: 1 }}
        />
        <TextInput label={t("fields.avatar")} description={t("fields.avatarHint")} inputWrapperOrder={["label", "input", "description", "error"]} value={draft.avatar} onChange={(event) => { set("avatar", event.currentTarget.value); }} style={{ flex: 1 }} />
      </Group>
      <Textarea label={t("fields.description")} value={draft.description} onChange={(event) => { set("description", event.currentTarget.value); }} autosize minRows={2} />
      <Textarea
        label={t("fields.instructions")}
        description={t("fields.instructionsHint")}
        value={draft.instructions}
        onChange={(event) => { set("instructions", event.currentTarget.value); }}
        autosize
        minRows={3}
      />
      <TagsInput label={t("fields.specialties")} description={t("fields.specialtiesHint")} value={[...draft.specialties]} onChange={(next) => { set("specialties", next); }} comboboxProps={{ withinPortal: false }} />
      <TextInput label={t("fields.style")} value={draft.style} onChange={(event) => { set("style", event.currentTarget.value); }} />
      <Stack gap={4}>
        <Text size="sm" fw={500}>
          {t("fields.seats")}
        </Text>
        <Text size="xs" c="dimmed">
          {t("fields.seatsHint")}
        </Text>
        {draft.seats.map((row, index) => (
          <SeatFields
            key={row.key}
            row={row}
            number={index + 1}
            onChange={(next) => { set("seats", draft.seats.map((candidate) => (candidate.key === row.key ? next : candidate))); }}
            onRemove={() => { set("seats", draft.seats.filter((candidate) => candidate.key !== row.key)); }}
          />
        ))}
        <Button
          size="xs"
          variant="subtle"
          leftSection={<IconPlus size={14} />}
          style={{ alignSelf: "flex-start" }}
          onClick={() => {
            set("seats", [...draft.seats, { key: nextKey, choice: null, effort: null }]);
            setNextKey(nextKey + 1);
          }}
        >
          {t("fields.addSeat")}
        </Button>
      </Stack>
      <Group justify="flex-end" gap="xs">
        <Button variant="default" onClick={onCancel}>
          {t("form.cancel")}
        </Button>
        <Button onClick={save} loading={busy}>
          {creating ? t("form.create") : t("form.save")}
        </Button>
      </Group>
    </Stack>
  );
};
