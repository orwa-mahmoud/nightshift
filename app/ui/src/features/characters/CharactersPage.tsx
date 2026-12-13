import type { Character, CharacterChange, CharacterChoice, CharactersResponse, EffectiveCharacter } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Modal, Paper, Stack, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { chooseCharacter, createCharacter, changeCharacter, refreshCharacters, useCharacters } from "@shared/characters/api";
import { CharacterAvatar, CharacterPicker, useCharacterLookup, usePlainView } from "@shared/characters/characters";
import { useProjects } from "@shared/projects/use-projects";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { StateView } from "@shared/ui/StateView";
import { IconHistory, IconPencil, IconPlus } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { CharacterForm } from "./CharacterForm";
import { type CharacterDraft, changeOf, creationOf, draftOf, EMPTY_DRAFT } from "./draft";
import { useCharacterActions } from "./use-character-actions";
import { WorkHistory } from "./WorkHistory";

type ExampleKey = keyof typeof CHARACTER_EXAMPLES;
const EXAMPLE_KEYS = Object.keys(CHARACTER_EXAMPLES) as ExampleKey[];

/** Every change the page makes, each the same for a click and for the assistant, followed by reading the characters again. */
export const useCharacterChanges = () => {
  const queryClient = useQueryClient();
  const after = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    refreshCharacters(queryClient);
    return result;
  };
  const afterChoice = async (choice: CharacterChoice): Promise<CharactersResponse> => {
    const result = await chooseCharacter(choice);
    refreshCharacters(queryClient, result);
    return result;
  };
  return {
    create: (change: CharacterChange) => after(createCharacter(change)),
    change: (id: string, change: CharacterChange) => after(changeCharacter(id, change)),
    retire: (id: string) => after(changeCharacter(id, { retired: true })),
    restore: (id: string) => after(changeCharacter(id, { retired: false })),
    choose: afterChoice,
  };
};

export type CharacterChanges = ReturnType<typeof useCharacterChanges>;

/** Runs one click's call and keeps its outcome: pending while it runs, and what went wrong afterwards. */
const useCall = (place: string) => {
  const { t } = useTranslation();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(
    async (call: () => Promise<unknown>): Promise<boolean> => {
      setPending(true);
      setError(null);
      try {
        await call();
        return true;
      } catch (cause) {
        reportError(cause, place);
        setError(t(`errors.${cause instanceof ApiError ? cause.code : "internal"}`));
        return false;
      } finally {
        setPending(false);
      }
    },
    [place, t],
  );
  return { run, pending, error };
};

/** One character: its mark, name, what it is for, and what the person can do with it. */
const CharacterCard = ({ character, onEdit, onWork, changes }: Readonly<{ character: Character; onEdit: () => void; onWork: () => void; changes: CharacterChanges }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const call = useCall(character.retired ? "character.restore" : "character.retire");
  const name = { name: character.name };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="character" data-character={character.id} style={{ opacity: character.retired ? 0.7 : 1 }}>
      <Stack gap="xs">
        <Group gap="xs" wrap="nowrap">
          <CharacterAvatar character={character} />
          <Text fw={600} size="sm">
            {character.name}
          </Text>
          {character.retired && <Badge variant="light" color="gray">{t("list.retired")}</Badge>}
        </Group>
        {character.description !== "" && <Text size="sm">{character.description}</Text>}
        {character.specialties.length > 0 && (
          <Text size="xs" c="dimmed">
            {t("list.specialties", { list: character.specialties.join(", ") })}
          </Text>
        )}
        <Group gap="xs">
          {!character.retired && (
            <Button size="compact-xs" variant="light" leftSection={<IconPencil size={14} />} aria-label={t("actions.editOf", name)} onClick={onEdit}>
              {t("actions.edit")}
            </Button>
          )}
          <Button size="compact-xs" variant="subtle" leftSection={<IconHistory size={14} />} aria-label={t("actions.workOf", name)} onClick={onWork}>
            {t("actions.work")}
          </Button>
          {character.retired ? (
            <Button size="compact-xs" variant="subtle" aria-label={t("actions.restoreOf", name)} loading={call.pending} onClick={() => { void call.run(() => changes.restore(character.id)); }}>
              {t("actions.restore")}
            </Button>
          ) : (
            <Button size="compact-xs" variant="subtle" color="red" aria-label={t("actions.retireOf", name)} loading={call.pending} onClick={() => { void call.run(() => changes.retire(character.id)); }}>
              {t("actions.retire")}
            </Button>
          )}
        </Group>
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
    </Paper>
  );
};

/** The person's default, and each project's own choice, each with a reset. */
const Choices = ({ response, changes }: Readonly<{ response: CharactersResponse; changes: CharacterChanges }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const projects = useProjects();
  const lookup = useCharacterLookup();
  const call = useCall("character.choose");
  const personal: EffectiveCharacter = { character: response.personDefault, from: response.personDefault === null ? null : CHARACTER_SCOPES.person };
  const choose = (choice: CharacterChoice) => { void call.run(() => changes.choose(choice)); };
  const defaultName = lookup(response.personDefault)?.name ?? t("pick.none");
  return (
    <Section title={t("choices.label")}>
      <Stack gap="sm">
        <Text size="xs" c="dimmed">
          {t("choices.hint")}
        </Text>
        <Group justify="space-between" wrap="nowrap" data-testid="character-choice" data-scope="person">
          <Text size="sm">{t("choices.person")}</Text>
          <CharacterPicker
            effective={personal}
            scope={CHARACTER_SCOPES.person}
            label={t("choices.person")}
            place={t("choices.personPlace")}
            busy={call.pending}
            onChoose={(character) => { choose({ scope: CHARACTER_SCOPES.person, character }); }}
          />
        </Group>
        <Text size="sm" fw={500}>
          {t("choices.projects")}
        </Text>
        {(projects.data?.projects ?? []).length === 0 && <Text size="xs" c="dimmed">{t("choices.noProjects")}</Text>}
        {(projects.data?.projects ?? []).map((project) => {
          const own = response.projects[project.id] ?? null;
          const effective: EffectiveCharacter = own === null ? personal : { character: own, from: CHARACTER_SCOPES.project };
          return (
            <Group key={project.id} justify="space-between" wrap="nowrap" data-testid="character-choice" data-scope="project" data-project={project.id}>
              <Stack gap={0} style={{ minInlineSize: 0 }}>
                <Text size="sm" truncate>
                  {project.name}
                </Text>
                {own === null && (
                  <Text size="xs" c="dimmed">
                    {t("choices.followsDefault", { name: defaultName })}
                  </Text>
                )}
              </Stack>
              <CharacterPicker
                effective={effective}
                scope={CHARACTER_SCOPES.project}
                label={t("choices.projectOf", { project: project.name })}
                place={project.name}
                busy={call.pending}
                onChoose={(character) => { choose({ scope: CHARACTER_SCOPES.project, target: project.id, character }); }}
              />
            </Group>
          );
        })}
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
    </Section>
  );
};

/** What the form is open for: a new character, from nothing or an example, or a change to one. */
type Editing = { readonly kind: "new"; readonly draft: CharacterDraft } | { readonly kind: "change"; readonly character: Character };

/**
 * The person's characters: make one from nothing or from an example, change every field, retire
 * one, read what each did, and choose the person's default and each project's character.
 */
export const CharactersPage = () => {
  const { t } = useTranslation(NAMESPACES.characters);
  const characters = useCharacters();
  const changes = useCharacterChanges();
  const plain = usePlainView();
  const title = useAgentTitle();
  const [editing, setEditing] = useState<Editing | null>(null);
  const [workOf, setWorkOf] = useState<Character | null>(null);
  const save = useCall(editing?.kind === "change" ? "character.change" : "character.create");
  useCharacterActions(characters.data, changes);
  const response = characters.data;
  const active = response?.characters.filter((character) => !character.retired) ?? [];
  const retired = response?.characters.filter((character) => character.retired) ?? [];
  const fromExample = (key: ExampleKey) => {
    setEditing({ kind: "new", draft: { ...EMPTY_DRAFT, name: t(`examples.${key}.name`), description: t(`examples.${key}.description`), example: CHARACTER_EXAMPLES[key] } });
  };
  const submit = (draft: CharacterDraft) => {
    if (editing === null) return;
    const work = editing.kind === "new" ? () => changes.create(creationOf(draft)) : () => changes.change(editing.character.id, changeOf(editing.character, draft));
    void save.run(work).then((done) => { if (done) setEditing(null); });
  };
  const card = (character: Character) => (
    <CharacterCard key={character.id} character={character} changes={changes} onEdit={() => { setEditing({ kind: "change", character }); }} onWork={() => { setWorkOf(character); }} />
  );
  return (
    <QueryState isPending={characters.isPending} error={characters.error} hasData={response !== undefined} onRetry={() => void characters.refetch()}>
      {response !== undefined && (
        <Stack gap="lg">
          <PageHeading name={t("title")} />
          <Text size="sm">{t("intro")}</Text>
          {plain && (
            <Text size="sm" c="dimmed" role="status" data-testid="plain-notice">
              {t("plainNotice")}
            </Text>
          )}
          <Section title={t("list.label")}>
            <Stack gap="sm">
              <Group gap="xs">
                <Button size="xs" leftSection={<IconPlus size={14} />} onClick={() => { setEditing({ kind: "new", draft: EMPTY_DRAFT }); }}>
                  {t("new.blank")}
                </Button>
              </Group>
              <Stack gap={4}>
                <Text size="sm" fw={500}>
                  {t("new.fromExample")}
                </Text>
                <Text size="xs" c="dimmed">
                  {t("new.examplesHint")}
                </Text>
                <Group gap={6} data-testid="character-examples">
                  {EXAMPLE_KEYS.map((key) => (
                    <Button key={key} size="compact-xs" variant="default" onClick={() => { fromExample(key); }}>
                      {t(`examples.${key}.name`)}
                    </Button>
                  ))}
                </Group>
              </Stack>
              {active.length === 0 ? <Text size="sm" c="dimmed">{t("list.empty")}</Text> : active.map(card)}
            </Stack>
          </Section>
          {retired.length > 0 && (
            <Section title={t("list.retired")}>
              <Stack gap="sm">
                <Text size="xs" c="dimmed">
                  {t("list.retiredHint")}
                </Text>
                {retired.map(card)}
              </Stack>
            </Section>
          )}
          <Choices response={response} changes={changes} />
          <Modal opened={editing !== null} onClose={() => { setEditing(null); }} title={editing?.kind === "change" ? t("actions.editOf", { name: editing.character.name }) : t("new.title")} size="lg">
            {editing !== null && (
              <Stack gap="sm">
                <CharacterForm
                  initial={editing.kind === "change" ? draftOf(editing.character) : editing.draft}
                  creating={editing.kind === "new"}
                  busy={save.pending}
                  onSave={submit}
                  onCancel={() => { setEditing(null); }}
                />
                {save.error !== null && <StateView state={{ kind: "failed", message: save.error }} />}
              </Stack>
            )}
          </Modal>
          <Modal opened={workOf !== null} onClose={() => { setWorkOf(null); }} title={workOf === null ? "" : t("work.title", { name: workOf.name })} size="lg">
            {workOf !== null && <WorkHistory characterId={workOf.id} agentTitle={title} />}
          </Modal>
        </Stack>
      )}
    </QueryState>
  );
};
