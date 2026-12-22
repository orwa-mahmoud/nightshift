import type { ColumnInput } from "@adapttable/mantine";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { TFunction } from "i18next";
import type { Character, CharacterChange, CharacterChoice, CharactersResponse, EffectiveCharacter } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useAgentTitle } from "@shared/agents/use-agents";
import { chooseCharacter, createCharacter, changeCharacter, refreshCharacters, useCharacters } from "@shared/characters/api";
import { CharacterAvatar, CharacterPicker, useCharacterLookup, usePlainView } from "@shared/characters/characters";
import { useProjectNames } from "@shared/project-names";
import { useProjects } from "@shared/projects/use-projects";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { useSettingsTrail } from "@shared/more-pages";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { IconHistory, IconPencil } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { CharacterForm } from "./CharacterForm";
import { type CharacterDraft, changeOf, creationOf, draftOf, EMPTY_DRAFT } from "./draft";
import { useCharacterActions } from "./use-character-actions";
import { SkillLibrary } from "./SkillLibrary";
import { useCall } from "./use-call";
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

/** What a person can do with a character: change it, read what it did, retire it or bring it back. */
interface CharacterActs {
  readonly changes: CharacterChanges;
  readonly onEdit: (character: Character) => void;
  readonly onWork: (character: Character) => void;
}

/** A character's actions, the same on its card and in its row. */
const CharacterActions = ({ character, acts }: Readonly<{ character: Character; acts: CharacterActs }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const call = useCall(character.retired ? "character.restore" : "character.retire");
  const name = { name: character.name };
  return (
    <Stack gap={4}>
      <Group gap="xs">
        {!character.retired && (
          <Button size="compact-xs" variant="light" leftSection={<IconPencil size={14} />} aria-label={t("actions.editOf", name)} onClick={() => { acts.onEdit(character); }}>
            {t("actions.edit")}
          </Button>
        )}
        <Button size="compact-xs" variant="subtle" leftSection={<IconHistory size={14} />} aria-label={t("actions.workOf", name)} onClick={() => { acts.onWork(character); }}>
          {t("actions.work")}
        </Button>
        {/* Retiring takes nothing away for good: the same place brings the character back. */}
        {character.retired ? (
          <Button size="compact-xs" variant="subtle" aria-label={t("actions.restoreOf", name)} loading={call.pending} onClick={() => { void call.run(() => acts.changes.restore(character.id)); }}>
            {t("actions.restore")}
          </Button>
        ) : (
          <Button size="compact-xs" variant="subtle" color="red" aria-label={t("actions.retireOf", name)} loading={call.pending} onClick={() => { void call.run(() => acts.changes.retire(character.id)); }}>
            {t("actions.retire")}
          </Button>
        )}
      </Group>
      {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
    </Stack>
  );
};

const CharacterName = ({ character }: Readonly<{ character: Character }>) => (
  <Group gap="xs" wrap="nowrap">
    <CharacterAvatar character={character} />
    <Text fw={600} size="sm">
      {character.name}
    </Text>
  </Group>
);

/** The keys of the skills a character has in use, in its order. */
const skillKeysOf = (character: Character): string =>
  character.skills
    .filter((skill) => skill.enabled)
    .map((skill) => skill.key)
    .join(", ");

const CHARACTER_STATES = ["active", "retired"] as const;
const stateOf = (character: Character): (typeof CHARACTER_STATES)[number] => (character.retired ? "retired" : "active");

const CharacterState = ({ character }: Readonly<{ character: Character }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return <Badge color={character.retired ? "gray" : "teal"}>{t(`list.states.${stateOf(character)}`)}</Badge>;
};

const CharacterCard = ({ character, acts }: Readonly<{ character: Character; acts: CharacterActs }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return (
    <Stack gap="xs" data-testid="character" data-character={character.id}>
      <Group justify="space-between" wrap="nowrap">
        <CharacterName character={character} />
        <CharacterState character={character} />
      </Group>
      {character.instructions !== "" && <Text size="sm" lineClamp={3} dir="auto">{character.instructions}</Text>}
      {skillKeysOf(character) !== "" && (
        <Text size="xs" c="dimmed">
          {t("list.skills", { list: skillKeysOf(character) })}
        </Text>
      )}
      <CharacterActions character={character} acts={acts} />
    </Stack>
  );
};

const characterColumns = (t: TFunction<typeof NAMESPACES.characters>, actions: string, acts: CharacterActs): ColumnInput<Character>[] => [
  { key: "name", header: t("list.columns.name"), sortable: true, sortValue: (character) => character.name, accessor: (character) => <CharacterName character={character} /> },
  { key: "instructions", header: t("list.columns.instructions"), accessor: (character) => <Text size="sm" lineClamp={2} dir="auto">{character.instructions}</Text> },
  { key: "skills", header: t("list.columns.skills"), accessor: skillKeysOf },
  {
    key: "state",
    header: t("list.columns.state"),
    sortable: true,
    sortValue: stateOf,
    filter: { type: "select", external: true, options: CHARACTER_STATES.map((state) => ({ value: state, label: t(`list.states.${state}`) })), getValue: stateOf },
    accessor: (character) => <CharacterState character={character} />,
  },
  { key: "actions", header: actions, accessor: (character) => <CharacterActions character={character} acts={acts} /> },
];

/** The person's default, and each project's own choice, each with a reset. */
const Choices = ({ response, changes }: Readonly<{ response: CharactersResponse; changes: CharacterChanges }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const projects = useProjects();
  const projectNames = useProjectNames();
  const lookup = useCharacterLookup();
  const call = useCall("character.choose");
  const personal: EffectiveCharacter = { character: response.personDefault, from: response.personDefault === null ? null : CHARACTER_SCOPES.person };
  const choose = (choice: CharacterChoice) => { void call.run(() => changes.choose(choice)); };
  const defaultName = lookup(response.personDefault)?.name ?? t(response.personDefault === null ? "pick.none" : "pick.gone");
  // With no character and no choice made, every picker would open onto nothing.
  if (response.characters.length === 0 && response.personDefault === null && Object.keys(response.projects).length === 0) {
    return (
      <Section title={t("choices.label")}>
        <Text size="sm" c="dimmed" data-testid="character-choices-empty">
          {t("choices.none")}
        </Text>
      </Section>
    );
  }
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
        <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
          {projects.data?.projects.length === 0 && (
            <Text size="xs" c="dimmed">
              {t("choices.noProjects")}{" "}
              <Anchor inherit component={Link} to={PROJECTS_LIST_PATH}>
                {t("choices.addProject")}
              </Anchor>
            </Text>
          )}
          {projects.data?.projects.map((project) => {
            const name = projectNames.get(project.id) ?? project.name;
            const own = response.projects[project.id] ?? null;
            const effective: EffectiveCharacter = own === null ? personal : { character: own, from: CHARACTER_SCOPES.project };
            return (
              <Group key={project.id} justify="space-between" wrap="nowrap" data-testid="character-choice" data-scope="project" data-project={project.id}>
                <Stack gap={0} style={{ minInlineSize: 0 }}>
                  <Text size="sm" truncate>
                    {name}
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
                  label={t("choices.projectOf", { project: name })}
                  place={name}
                  busy={call.pending}
                  onChoose={(character) => { choose({ scope: CHARACTER_SCOPES.project, target: project.id, character }); }}
                />
              </Group>
            );
          })}
        </QueryState>
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
    </Section>
  );
};

/** What the form is open for: a new character, from nothing or an example, or a change to one. */
type Editing = { readonly kind: "new"; readonly draft: CharacterDraft } | { readonly kind: "change"; readonly character: Character };

/**
 * The person's characters: make one from nothing or from an example, change every field and its
 * skills, retire one, read what each did, choose the person's default and each project's
 * character, and keep the skills characters are given.
 */
export const CharactersPage = () => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const trail = useSettingsTrail("characters");
  const characters = useCharacters();
  const changes = useCharacterChanges();
  const plain = usePlainView();
  const title = useAgentTitle();
  const [editing, setEditing] = useState<Editing | null>(null);
  const [workOf, setWorkOf] = useState<Character | null>(null);
  const save = useCall(editing?.kind === "change" ? "character.change" : "character.create");
  const { setTyped, done, close, question } = useUnsaved(() => {
    setEditing(null);
    save.clear();
  });
  useCharacterActions(characters.data, changes);
  const response = characters.data;
  const acts = useMemo<CharacterActs>(() => ({ changes, onEdit: (character) => { setEditing({ kind: "change", character }); }, onWork: setWorkOf }), [changes]);
  const columns = useMemo(() => characterColumns(t, tCommon("columns.actions"), acts), [t, tCommon, acts]);
  const card = useCallback((character: Character) => <CharacterCard character={character} acts={acts} />, [acts]);
  // The ones in use come first; a retired one stays listed, to be read or brought back.
  const rows = useMemo(() => [...(response?.characters ?? [])].sort((left, right) => Number(left.retired) - Number(right.retired)), [response]);
  const fromExample = (key: ExampleKey) => {
    setEditing({ kind: "new", draft: { ...EMPTY_DRAFT, name: t(`examples.${key}.name`), instructions: t(`examples.${key}.instructions`), example: CHARACTER_EXAMPLES[key] } });
  };
  const submit = (draft: CharacterDraft) => {
    if (editing === null) return;
    const work = editing.kind === "new" ? () => changes.create(creationOf(draft)) : () => changes.change(editing.character.id, changeOf(editing.character, draft));
    void save.run(work).then((saved) => { if (saved) done(); });
  };
  return (
    <QueryState isPending={characters.isPending} error={characters.error} hasData={response !== undefined} onRetry={() => void characters.refetch()}>
      {response !== undefined && (
        <Stack gap="lg">
          <PageHeading name={t("title")} trail={trail} />
          <Text size="sm">{t("intro")}</Text>
          {plain && (
            <Text size="sm" c="dimmed" role="status" data-testid="plain-notice">
              {t("plainNotice")}
            </Text>
          )}
          <PagePrimary label={t("new.blank")} onClick={() => { setEditing({ kind: "new", draft: EMPTY_DRAFT }); }} />
          <Section title={t("new.fromExample")}>
            <Stack gap={6}>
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
          </Section>
          {rows.length === 0 ? (
            <StateView state={{ kind: "empty", message: t("list.empty"), action: { label: t("new.blank"), onClick: () => { setEditing({ kind: "new", draft: EMPTY_DRAFT }); } } }} />
          ) : (
            <CatalogTable<Character> tableId="characters" label={t("list.label")} rows={rows} rowKey={(character) => character.id} columns={columns} card={card} />
          )}
          <Choices response={response} changes={changes} />
          <SkillLibrary />
          <Dialog opened={editing !== null} onClose={close} title={editing?.kind === "change" ? t("actions.editOf", { name: editing.character.name }) : t("new.title")} size="lg">
            {editing !== null && (
              <CharacterForm
                initial={editing.kind === "change" ? draftOf(editing.character) : editing.draft}
                creating={editing.kind === "new"}
                busy={save.pending}
                problem={save.error !== null && <StateView state={{ kind: "failed", message: save.error }} />}
                onTyped={setTyped}
                onSave={submit}
                onCancel={close}
              />
            )}
          </Dialog>
          {question}
          <Dialog opened={workOf !== null} onClose={() => { setWorkOf(null); }} title={workOf === null ? "" : t("work.title", { name: workOf.name })} size="lg">
            {workOf !== null && <WorkHistory characterId={workOf.id} agentTitle={title} />}
          </Dialog>
        </Stack>
      )}
    </QueryState>
  );
};
