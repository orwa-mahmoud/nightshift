import { IconMasksTheater } from "@tabler/icons-react";
import { type Character, CHARACTER_EXAMPLES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useCharacters } from "@shared/characters/api";
import { usePlainView } from "@shared/characters/characters";
import { EXAMPLE_KEYS, type ExampleKey } from "@shared/characters/examples";
import { useSettingsTrail } from "@shared/more-pages";
import { PageAction, PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { CharacterForm } from "./CharacterForm";
import { type CharacterDraft, changeOf, creationOf, draftOf, EMPTY_DRAFT } from "./draft";
import { useCharacterActions } from "./use-character-actions";
import { SkillLibrary } from "./SkillLibrary";
import { useCall } from "./use-call";
import { WorkHistory } from "./WorkHistory";
import { CharacterChoices } from "./CharacterChoices";
import { CharacterList } from "./CharacterList";
import { useCharacterChanges } from "./use-character-changes";

/** What the form is open for: a new character, from nothing or an example, or a change to one. */
type Editing = { readonly kind: "new"; readonly draft: CharacterDraft } | { readonly kind: "change"; readonly character: Character };

/**
 * The person's characters: make one from nothing or from an example, change every field and its
 * skills, retire one, read what each did, choose the person's default and each project's
 * character, and keep the skills characters are given.
 */
export const CharactersPage = () => {
  const { t } = useTranslation(NAMESPACES.characters);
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
  const edit = useCallback((character: Character) => { setEditing({ kind: "change", character }); }, []);
  const fromExample = (key: ExampleKey) => {
    setEditing({ kind: "new", draft: { ...EMPTY_DRAFT, name: t(`examples.${key}.name`), instructions: t(`examples.${key}.instructions`), example: CHARACTER_EXAMPLES[key] } });
  };
  const submit = (draft: CharacterDraft): Promise<boolean> => {
    if (editing === null) return Promise.resolve(false);
    const work = editing.kind === "new" ? () => changes.create(creationOf(draft)) : () => changes.change(editing.character.id, changeOf(editing.character, draft));
    return save.run(work);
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
          {EXAMPLE_KEYS.map((key) => (
            <PageAction key={key} group={t("new.fromExample")} label={t(`examples.${key}.name`)} onClick={() => { fromExample(key); }} />
          ))}
          {response.characters.length === 0 ? (
            <StateView state={{ kind: "empty", icon: IconMasksTheater, title: t("list.emptyTitle"), message: t("list.empty"), action: { label: t("new.blank"), onClick: () => { setEditing({ kind: "new", draft: EMPTY_DRAFT }); } } }} />
          ) : (
            <CharacterList characters={response.characters} changes={changes} onEdit={edit} onWork={setWorkOf} />
          )}
          <CharacterChoices response={response} changes={changes} />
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
                onSaved={done}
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
