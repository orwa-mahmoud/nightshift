import { seatText } from "@contracts/agents";
import type { Character, CharacterScope, CharacterSeat, EffectiveCharacter } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Avatar, Button, Group, Select, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";
import { useCharacterSettings } from "../settings/use-settings";
import { withSaved } from "../ui/choices";
import { IN_POPOVER } from "../ui/in-popover";
import { useCharacters } from "./api";

/** A preferred seat as a model picker's value. */
export const seatChoiceOf = (seat: CharacterSeat): string =>
  seatText({ host: seat.host, ...(seat.connection === null ? {} : { connection: seat.connection }), ...(seat.model === null ? {} : { model: seat.model }) });

/** Every character by its id, retired ones included, so a name already chosen somewhere still reads. */
export const useCharacterLookup = (): ((id: string | null) => Character | undefined) => {
  const characters = useCharacters().data?.characters ?? [];
  return (id) => (id === null ? undefined : characters.find((character) => character.id === id));
};

/** A character's mark: its own, else the first letter of its name. */
export const CharacterAvatar = ({ character }: Readonly<{ character: Pick<Character, "avatar" | "name"> }>) => (
  <Avatar size="sm" radius="xl" color="initials" name={character.name} data-testid="character-avatar" aria-hidden>
    {character.avatar === "" ? undefined : character.avatar}
  </Avatar>
);

/** Whether agents show by their agent and model alone, with nothing of a character: no name, mark or role label. */
export const usePlainView = (): boolean => useCharacterSettings().plain;

/** The character that applies somewhere and where it was chosen. A place in plain view leaves it out. */
export const EffectiveCharacterTag = ({ effective }: Readonly<{ effective: EffectiveCharacter }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const isRead = useCharacters().data !== undefined;
  const character = useCharacterLookup()(effective.character);
  if (effective.character === null) {
    return (
      <Text size="xs" c="dimmed" data-testid="effective-character" data-character="">
        {t("pick.none")}
      </Text>
    );
  }
  const name = character?.name ?? (isRead ? t("pick.gone") : tCommon("states.loading"));
  return (
    <Group gap={6} wrap="nowrap" data-testid="effective-character" data-character={effective.character} style={{ minInlineSize: 0 }}>
      <CharacterAvatar character={{ name, avatar: character?.avatar ?? "" }} />
      <Text size="sm" fw={500} truncate>
        {name}
      </Text>
      {effective.from !== null && (
        <Text size="xs" c="dimmed" truncate>
          {t(`from.${effective.from}`)}
        </Text>
      )}
    </Group>
  );
};

/**
 * Choosing a character in one scope: the characters not retired, and a reset that clears this
 * scope's own choice so a wider one applies again. A place in plain view leaves it out.
 */
export const CharacterPicker = ({ effective, scope, label, place, onChoose, busy = false, inPopover = false }: Readonly<{
  effective: EffectiveCharacter;
  /** The scope this place chooses in. */
  scope: CharacterScope;
  /** What the picker is named by, for a screen reader. */
  label: string;
  /** What the choice is for, as the reset names it, such as "this conversation". */
  place: string;
  /** Chooses a character for this scope; null clears this scope's choice. */
  onChoose: (character: string | null) => void;
  busy?: boolean;
  /** Whether it sits in a popover that a press outside closes. */
  inPopover?: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const read = useCharacters();
  const characters = read.data?.characters ?? [];
  const own = effective.from === scope ? effective.character : null;
  const offered = characters.filter((character) => !character.retired || character.id === own);
  const data = offered.map((character) => ({ value: character.id, label: character.retired ? t("pick.retiredName", { name: character.name }) : character.name }));
  /** Why the list has nothing to pick: it is read, could not be read, holds no character yet, or none of that name. */
  const nothing = (): string => {
    if (read.data === undefined) return read.isPending ? tCommon("states.loading") : tCommon(`errors.${errorCodeOf(read.error)}`);
    return data.length === 0 ? t("pick.noneYet") : tCommon("states.noMatch");
  };
  return (
    <Group gap={4} wrap="nowrap">
      <Select
        size="xs"
        aria-label={label}
        placeholder={t("pick.placeholder")}
        data={withSaved(data, [own], () => (read.data === undefined ? tCommon("states.loading") : t("pick.gone")))}
        value={own}
        onChange={(value) => { if (value !== null && value !== own) onChoose(value); }}
        nothingFoundMessage={nothing()}
        searchable
        allowDeselect={false}
        disabled={busy}
        comboboxProps={inPopover ? IN_POPOVER : {}}
        data-testid="character-picker"
        style={{ minInlineSize: 140 }}
      />
      {own !== null && (
        <Button size="compact-xs" variant="subtle" aria-label={t("pick.resetOf", { place })} disabled={busy} onClick={() => { onChoose(null); }}>
          {t("pick.reset")}
        </Button>
      )}
    </Group>
  );
};
