import { type ListColumns, useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { TFunction } from "i18next";
import type { Character } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Stack, Text } from "@mantine/core";
import { CharacterAvatar } from "@shared/characters/characters";
import { StateView } from "@shared/ui/StateView";
import { IconHistory, IconPencil } from "@tabler/icons-react";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useCall } from "./use-call";
import type { CharacterChanges } from "./use-character-changes";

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

const characterColumns = (t: TFunction<typeof NAMESPACES.characters>, actions: string, shared: ListColumns, acts: CharacterActs): ColumnInput<Character>[] => [
  { key: "name", header: shared.name, sortable: true, sortValue: (character) => character.name, accessor: (character) => <CharacterName character={character} /> },
  { key: "instructions", header: t("list.columns.instructions"), sortable: true, sortValue: (character) => character.instructions || null, accessor: (character) => <Text size="sm" lineClamp={2} dir="auto">{character.instructions}</Text> },
  { key: "skills", header: t("list.columns.skills"), sortable: true, sortValue: (character) => skillKeysOf(character) || null, accessor: skillKeysOf },
  {
    key: "state",
    header: t("list.columns.state"),
    sortable: true,
    sortValue: stateOf,
    filter: { type: "select", external: true, options: CHARACTER_STATES.map((state) => ({ value: state, label: t(`list.states.${state}`) })), getValue: stateOf },
    accessor: (character) => <CharacterState character={character} />,
  },
  shared.created({ at: (character) => character.createdAt }),
  { key: "actions", header: actions, accessor: (character) => <CharacterActions character={character} acts={acts} /> },
];

/** The person's characters, as cards or as a table, with what can be done with each. The ones in use come first; a retired one stays listed, to be read or brought back. */
export const CharacterList = ({ characters, changes, onEdit, onWork }: Readonly<{ characters: readonly Character[] } & CharacterActs>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const acts = useMemo<CharacterActs>(() => ({ changes, onEdit, onWork }), [changes, onEdit, onWork]);
  const shared = useListColumns();
  const columns = useMemo(() => characterColumns(t, tCommon("columns.actions"), shared, acts), [t, tCommon, shared, acts]);
  const card = useCallback((character: Character) => <CharacterCard character={character} acts={acts} />, [acts]);
  const rows = useMemo(() => [...characters].sort((left, right) => Number(left.retired) - Number(right.retired)), [characters]);
  return <CatalogTable<Character> tableId="characters" label={t("list.label")} rows={rows} rowKey={(character) => character.id} columns={columns} card={card} />;
};
