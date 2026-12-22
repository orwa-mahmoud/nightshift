import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";
import { CATALOG_ACTIONS } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Button, ColorInput, Group, Select, SimpleGrid, Stack, Text, TextInput, useMantineTheme } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogChange } from "./api";
import { Refusal } from "./Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopeOf, scopesFor } from "./scopes";
import { ScopeSelect } from "./ScopeSelect";
import { joinHeading, splitHeading } from "./sections";
import { SectionsEditor } from "./SectionsEditor";
import { useSections } from "./use-sections";
import { choicesOf, COLOUR_FACT, useFactWords } from "./words";

/** The colours offered for a label; any other can be picked. */
const COLOURS = ["#fa5252", "#fd7e14", "#fab005", "#40c057", "#12b886", "#15aabf", "#228be6", "#4c6ef5", "#7950f2", "#be4bdb", "#e64980", "#868e96"];

/** One value of a fact as a person picks it. */
export interface FactOption {
  readonly value: string;
  readonly label: string;
}

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entry: CatalogEntry;
  readonly text: string;
  readonly onDone: () => void;
  /** The facts the form asks for; the catalog's own unless the page shows some itself. */
  readonly facts?: readonly string[];
  /** What a fact is picked from, when the page knows more than the words of its kind; null for any other. */
  readonly options?: (fact: string) => readonly FactOption[] | null;
  /** Whether the lines before the first section are asked for. A profile keeps its choices there, which have fields of their own. */
  readonly intro?: boolean;
}

/** An entry open for editing in place: its fields as a form, its text beside them. Saving checks it first. */
export const EntryForm = ({ place, catalog, entry, text, onDone, facts: asked = catalog.factNames, options, intro = true }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const theme = useMantineTheme();
  const send = useCatalogChange(place, catalog.name);
  const own = scopeOf(entry.source);
  const [split] = useState(() => splitHeading(text));
  const [title, setTitle] = useState(entry.title);
  const [description, setDescription] = useState(entry.description);
  const sections = useSections(split.after);
  const scopes = scopesFor(place);
  const [scope, setScope] = useState<CatalogScope>(own ?? DEFAULT_SCOPE);
  /** The facts the person changed in their fields. The text holds every other one, and may be edited there. */
  const [facts, setFacts] = useState<Readonly<Record<string, string>>>({});
  const save = () => {
    send.mutate(
      { action: CATALOG_ACTIONS.save, scope, key: entry.key, title: title.trim(), description: description.trim(), facts, text: joinHeading({ ...split, after: sections.text }) },
      { onSuccess: onDone },
    );
  };
  return (
    <form
      data-testid="entry-form"
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="md">
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
          <Stack gap="sm">
            <TextInput label={t("form.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} required />
            <TextInput label={t("form.description")} value={description} onChange={(event) => { setDescription(event.currentTarget.value); }} />
            {asked.map((name) => {
              const choices = options?.(name) ?? choicesOf(name)?.map((choice) => ({ value: choice, label: words.value(choice) })) ?? null;
              const value = facts[name] ?? entry.facts.find((fact) => fact.name === name)?.value ?? "";
              const set = (next: string) => { setFacts({ ...facts, [name]: next }); };
              if (name === COLOUR_FACT) return <ColorInput key={name} label={words.name(name)} value={theme.colors[value]?.[6] ?? value} onChange={set} format="hex" swatches={COLOURS} swatchesPerRow={6} />;
              return choices === null ? (
                <TextInput key={name} label={words.name(name)} value={value} onChange={(event) => { set(event.currentTarget.value); }} dir="ltr" />
              ) : (
                <Select key={name} label={words.name(name)} value={value === "" ? null : value} onChange={(next) => { set(next ?? ""); }} data={choices} placeholder={t("form.keep")} clearable />
              );
            })}
            {own === null ? (
              <>
                <ScopeSelect label={t("form.saveTo")} scopes={scopes} value={scope} onChange={setScope} />
                <Text size="xs" c="dimmed">
                  {t("form.copyNote")}
                </Text>
              </>
            ) : null}
          </Stack>
          <SectionsEditor edited={sections} intro={intro} />
        </SimpleGrid>
        <Refusal error={send.error} />
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onDone}>
            {t("form.cancel")}
          </Button>
          <Button type="submit" loading={send.isPending} disabled={title.trim() === ""}>
            {t("form.save")}
          </Button>
        </Group>
      </Stack>
    </form>
  );
};
