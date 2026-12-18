import { DELEGATION_LEVELS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Button, Group, MultiSelect, Radio, Stack, Switch, Text, TextInput } from "@mantine/core";
import { useCatalog } from "@shared/catalog/context";
import { useCharacters } from "@shared/characters/api";
import { useSessions } from "@shared/chat/api";
import { useProjects } from "@shared/projects/use-projects";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { DelegationDraft } from "./draft";

/** The value the representative choice holds for the assistant with no character. */
const NO_CHARACTER = "";

const LEVELS = Object.values(DELEGATION_LEVELS);

/** Every field of a delegation; nothing is sent until the person saves. */
export const DelegationForm = ({ initial, granting, busy, onSave, onCancel }: Readonly<{
  initial: DelegationDraft;
  granting: boolean;
  busy: boolean;
  onSave: (draft: DelegationDraft) => void;
  onCancel: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const { t: tCommon } = useTranslation();
  const [draft, setDraft] = useState(initial);
  const catalog = useCatalog();
  const characters = (useCharacters().data?.characters ?? []).filter((character) => !character.retired || character.id === initial.representative);
  const projects = useProjects().data?.projects ?? [];
  const sessions = useSessions().data?.sessions ?? [];
  const actionKeys = [...new Set([...catalog.list().map((entry) => entry.key), ...draft.actions])].sort((a, b) => a.localeCompare(b));
  const set = <K extends keyof DelegationDraft>(field: K, value: DelegationDraft[K]) => { setDraft((current) => ({ ...current, [field]: value })); };
  return (
    <Stack gap="sm" data-testid="delegation-form">
      <Radio.Group label={t("form.representative")} value={draft.representative ?? NO_CHARACTER} onChange={(value) => { set("representative", value === NO_CHARACTER ? null : value); }}>
        <Stack gap={6} mt={4}>
          <Radio value={NO_CHARACTER} label={t("who.noCharacter")} />
          {characters.map((character) => (
            <Radio key={character.id} value={character.id} label={character.name} />
          ))}
        </Stack>
      </Radio.Group>
      <Radio.Group label={t("form.level")} value={draft.level} onChange={(value) => { set("level", value); }}>
        <Stack gap={6} mt={4}>
          {LEVELS.map((level) => (
            <Radio key={level} value={level} label={t(`levels.${level}.name`)} description={t(`levels.${level}.hint`)} />
          ))}
        </Stack>
      </Radio.Group>
      <MultiSelect
        label={t("form.projects")}
        placeholder={draft.projects.length === 0 ? t("form.everyProject") : undefined}
        data={projects.map((project) => ({ value: project.id, label: project.name }))}
        value={[...draft.projects]}
        onChange={(value) => { set("projects", value); }}
        searchable
        comboboxProps={{ withinPortal: false }}
      />
      <MultiSelect
        label={t("form.actions")}
        placeholder={draft.actions.length === 0 ? t("form.everyAction") : undefined}
        data={actionKeys}
        value={[...draft.actions]}
        onChange={(value) => { set("actions", value); }}
        searchable
        comboboxProps={{ withinPortal: false }}
      />
      <MultiSelect
        label={t("form.sessions")}
        placeholder={draft.sessions.length === 0 ? t("form.everySession") : undefined}
        data={sessions.map((session) => ({ value: session.id, label: session.title }))}
        value={[...draft.sessions]}
        onChange={(value) => { set("sessions", value); }}
        searchable
        comboboxProps={{ withinPortal: false }}
      />
      <Switch label={t("form.decisions")} checked={draft.decisions} onChange={(event) => { set("decisions", event.currentTarget.checked); }} />
      <Stack gap={2}>
        <TextInput type="datetime-local" label={t("form.until")} value={draft.until} onChange={(event) => { set("until", event.currentTarget.value); }} />
        <Text size="xs" c="dimmed">
          {t("form.untilHint")}
        </Text>
      </Stack>
      <Group justify="flex-end">
        <Button variant="default" onClick={onCancel}>
          {tCommon("actions.cancel")}
        </Button>
        <Button loading={busy} onClick={() => { onSave(draft); }}>
          {granting ? t("actions.grant") : tCommon("actions.save")}
        </Button>
      </Group>
    </Stack>
  );
};
