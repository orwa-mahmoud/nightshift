import type { ChatSessionSummary } from "@contracts/chat";
import { DELEGATION_LEVELS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Button, Group, MultiSelect, Radio, Select, Stack, Switch, TextInput } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useCharacters } from "@shared/characters/api";
import { useSessions } from "@shared/chat/api";
import { CHANGES, useChangeWords } from "@shared/delegation/change-words";
import { useDelegationNames } from "@shared/delegation/use-names";
import { useProjects } from "@shared/projects/use-projects";
import { withSaved } from "@shared/ui/choices";
import { type SyntheticEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { type DelegationDraft, endsInThePast, makesChanges } from "./draft";

/** The value the representative choice holds for the assistant with no character. */
const NO_CHARACTER = "";

const LEVELS = Object.values(DELEGATION_LEVELS);

/** Whether a conversation belongs to one of the projects picked, or to any while none is. */
const isIn = (projects: readonly string[], session: ChatSessionSummary): boolean => projects.length === 0 || (session.projectId !== null && projects.includes(session.projectId));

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
  const [now, setNow] = useState(() => new Date());
  const characters = useCharacters();
  const projects = useProjects();
  const sessions = useSessions();
  const names = useDelegationNames();
  const says = useChangeWords();
  const known = sessions.data?.sessions ?? [];
  const changing = makesChanges(draft.level);
  const past = endsInThePast(draft, initial, now);
  // Actions that make the same change in a person's eyes are one choice; one the app has no words for is offered only while the delegation holds it.
  const changes = new Map<string, readonly string[]>();
  for (const key of new Set([...CHANGES, ...draft.actions])) {
    const words = says(key, t("form.otherChange", { name: key }));
    changes.set(words, [...(changes.get(words) ?? []), key]);
  }
  const set = <K extends keyof DelegationDraft>(field: K, value: DelegationDraft[K]) => { setDraft((current) => ({ ...current, [field]: value })); };
  /** The projects picked, without the conversations of any other. */
  const setProjects = (picked: readonly string[]) => {
    setDraft((current) => ({ ...current, projects: picked, sessions: current.sessions.filter((id) => known.every((session) => session.id !== id || isIn(picked, session))) }));
  };
  /** What a field says while its list is read, or could not be. */
  const reading = (query: { readonly isPending: boolean; readonly error: Error | null; readonly data: unknown }) => {
    if (query.data !== undefined) return {};
    return query.isPending ? { description: tCommon("states.loading") } : { error: tCommon(`errors.${errorCodeOf(query.error)}`) };
  };
  const save = (event: SyntheticEvent) => {
    event.preventDefault();
    const at = new Date();
    setNow(at);
    if (!endsInThePast(draft, initial, at)) onSave(draft);
  };
  return (
    <form onSubmit={save} noValidate data-testid="delegation-form">
      <Stack gap="sm">
        <Select
          label={t("form.representative")}
          data={[
            { value: NO_CHARACTER, label: t("who.noCharacter") },
            ...withSaved((characters.data?.characters ?? []).filter((character) => !character.retired).map((character) => ({ value: character.id, label: character.name })), [draft.representative], names.characterName),
          ]}
          value={draft.representative ?? NO_CHARACTER}
          onChange={(value) => { if (value !== null) set("representative", value === NO_CHARACTER ? null : value); }}
          nothingFoundMessage={tCommon("states.noMatch")}
          searchable
          allowDeselect={false}
          {...reading(characters)}
        />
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
          data={withSaved((projects.data?.projects ?? []).map((project) => ({ value: project.id, label: project.name })), draft.projects, names.projectName)}
          value={[...draft.projects]}
          onChange={setProjects}
          nothingFoundMessage={projects.data?.projects.length === 0 ? t("form.noProjects") : tCommon("states.noMatch")}
          searchable
          {...reading(projects)}
        />
        {changing && (
          <>
            <MultiSelect
              label={t("form.actions")}
              placeholder={draft.actions.length === 0 ? t("form.everyAction") : undefined}
              data={[...changes.keys()].sort((a, b) => a.localeCompare(b))}
              value={[...changes].filter(([, keys]) => keys.some((key) => draft.actions.includes(key))).map(([words]) => words)}
              onChange={(value) => { set("actions", value.flatMap((words) => changes.get(words) ?? [])); }}
              nothingFoundMessage={tCommon("states.noMatch")}
              searchable
            />
            {/* Changes picked one by one say it themselves: answering a decision is one of them. */}
            {draft.actions.length === 0 && <Switch label={t("form.decisions")} description={t("form.decisionsHint")} checked={draft.decisions} onChange={(event) => { set("decisions", event.currentTarget.checked); }} />}
            <MultiSelect
              label={t("form.sessions")}
              description={t("form.sessionsHint")}
              placeholder={draft.sessions.length === 0 ? t("form.everySession") : undefined}
              data={withSaved(known.filter((session) => isIn(draft.projects, session)).map((session) => ({ value: session.id, label: names.sessionTitle(session.id, true) })), draft.sessions, (id) => names.sessionTitle(id, true))}
              value={[...draft.sessions]}
              onChange={(value) => { set("sessions", value); }}
              nothingFoundMessage={sessions.data !== undefined && known.every((session) => !isIn(draft.projects, session)) ? t("form.noSessions") : tCommon("states.noMatch")}
              searchable
              {...reading(sessions)}
            />
          </>
        )}
        <TextInput
          type="datetime-local"
          label={t("form.until")}
          description={t("form.untilHint")}
          inputWrapperOrder={["label", "input", "description", "error"]}
          value={draft.until}
          onChange={(event) => { set("until", event.currentTarget.value); }}
          error={past && t("form.untilPast")}
        />
        <Group justify="flex-end">
          <Button variant="default" onClick={onCancel} disabled={busy}>
            {tCommon("actions.cancel")}
          </Button>
          <Button type="submit" loading={busy}>
            {granting ? t("actions.grant") : tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
    </form>
  );
};
