import { CATALOG_ACTIONS, CATALOG_SCOPES, type Catalog, type CatalogEntry } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, convertHsvaTo, isColorValid, parseColor, SimpleGrid, Stack, Text, TextInput } from "@mantine/core";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChangedSince } from "../ui/ChangedSince";
import type { Choice } from "../ui/choices";
import { useHeldWords } from "../ui/held-words";
import { useCatalogSave } from "./api";
import { FactField } from "./FactField";
import { KeepFor } from "./KeepFor";
import { Refusal } from "./Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopeOf } from "./scopes";
import { joinHeading, splitHeading } from "./sections";
import { SectionsEditor } from "./SectionsEditor";
import { useKeeping } from "./use-keeping";
import { useSections } from "./use-sections";
import { CHECK_FACT_NAMES, COLOUR_FACT } from "./words";
import { DialogFooter } from "@shared/ui/DialogFooter";

/** One value of a fact as a person picks it. */
export type FactOption = Choice;

type Facts = Readonly<Record<string, string>>;

/** The entry as it was read when the form started from it. */
interface Started {
  readonly title: string;
  readonly description: string;
  readonly text: string;
}

/** What a person typed into an entry's form and has not saved. */
export interface EntryDraft {
  readonly from: Started;
  readonly title: string;
  readonly description: string;
  readonly facts: Facts;
  /** The text below the heading. */
  readonly below: string;
}

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entry: CatalogEntry;
  readonly text: string;
  /** Closes the form; told where the entry was saved when that is another place than the page's. */
  readonly onDone: (savedAt?: CatalogPlace) => void;
  /** The facts the form asks for; the catalog's own unless the page shows some itself. */
  readonly facts?: readonly string[];
  /** What a fact is picked from, when the page knows more than the words of its kind; null for any other. */
  readonly options?: (fact: string) => readonly FactOption[] | null;
  /** Whether the lines before the first section are asked for. A profile keeps its choices there, which have fields of their own. */
  readonly intro?: boolean;
  /** What was typed when the form was last open, which it opens with again. */
  readonly kept?: EntryDraft | null;
  /** Told what is typed and not saved, or null when there is nothing to lose. */
  readonly onTyped?: (draft: EntryDraft | null) => void;
}

/** A colour as an entry holds one, in six digits; anything that is not a colour stays as typed, for the check to name. */
const sixDigits = (colour: string): string => (isColorValid(colour) ? convertHsvaTo("hex", parseColor(colour)) : colour);

/** The facts a save sends: a colour in six digits, and all of a check's facts when none of them is left, so the check is taken out. */
const sentFacts = (changed: Facts, checkLeft: number): Facts => {
  const colour = changed[COLOUR_FACT];
  const emptied = CHECK_FACT_NAMES.some((name) => changed[name] !== undefined) && checkLeft === 0;
  return {
    ...changed,
    ...(colour === undefined ? {} : { [COLOUR_FACT]: sixDigits(colour) }),
    ...(emptied ? Object.fromEntries(CHECK_FACT_NAMES.map((name) => [name, ""])) : {}),
  };
};

/** An entry open for editing in place: its fields as a form, its text beside them. Saving checks it first. An entry that changes meanwhile is said, and saved over only on the person's word. */
export const EntryForm = ({ place, catalog, entry, text, onDone, facts: asked = catalog.factNames, options, intro = true, kept = null, onTyped }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const own = scopeOf(entry.source);
  const keeping = useKeeping(place, catalog, own ?? DEFAULT_SCOPE);
  const { scope } = keeping;
  const send = useCatalogSave(keeping.place, catalog.name, entry.key);
  /** The project chosen has an entry of its own at this key, which a save from here would write over. */
  const hasItsOwn = keeping.place !== place && keeping.catalog?.entries.some((each) => each.key === entry.key && scopeOf(each.source) === CATALOG_SCOPES.team) === true;
  const now: Started = { title: entry.title, description: entry.description, text };
  const [from, setFrom] = useState<Started>(kept?.from ?? now);
  const split = splitHeading(from.text);
  const [title, setTitle] = useState(kept?.title ?? entry.title);
  const [description, setDescription] = useState(kept?.description ?? entry.description);
  const sections = useSections(kept?.below ?? split.after);
  /** The facts the person changed in their fields. The text holds every other one, and may be edited there. */
  const [facts, setFacts] = useState<Facts>(kept?.facts ?? {});
  /** Whether Save was pressed while something was missing, so the fields say what. */
  const [pressed, setPressed] = useState(false);
  const savedFact = (name: string): string => entry.facts.find((fact) => fact.name === name)?.value ?? "";
  const factValue = (name: string): string => facts[name] ?? savedFact(name);

  const checkMissing = CHECK_FACT_NAMES.filter((name) => factValue(name).trim() === "");
  const checkLeft = CHECK_FACT_NAMES.length - checkMissing.length;
  const halfCheck = CHECK_FACT_NAMES.some((name) => facts[name] !== undefined) && checkLeft > 0 && checkMissing.length > 0;
  const untitled = title.trim() === "";

  const isTyped = title !== from.title || description !== from.description || Object.keys(facts).length > 0 || sections.text !== split.after;
  useHeldWords(isTyped);
  useEffect(() => {
    onTyped?.(isTyped ? { from, title, description, facts, below: sections.text } : null);
  }, [isTyped, from, title, description, facts, sections.text]);
  // A save of the form's own changes the entry too.
  const changedSince = from.text !== text && !send.isPending && send.data !== true;
  const startAgain = () => {
    setFrom(now);
    setTitle(now.title);
    setDescription(now.description);
    setFacts({});
    sections.startFrom(splitHeading(now.text).after);
  };
  /** Keeps the parts the person wrote; the rest stand as they are now. */
  const keepMine = () => {
    if (title === from.title) setTitle(now.title);
    if (description === from.description) setDescription(now.description);
    if (sections.text === split.after) sections.startFrom(splitHeading(now.text).after);
    setFrom(now);
  };
  if (changedSince && !isTyped) startAgain();
  const done = (savedAt?: CatalogPlace) => {
    onTyped?.(null);
    onDone(savedAt);
  };
  const save = () => {
    setPressed(true);
    if (changedSince || untitled || halfCheck || sections.unnamed || hasItsOwn || !keeping.ready) return;
    send.mutate(
      {
        change: { action: CATALOG_ACTIONS.save, scope, key: entry.key, title: title.trim(), description: description.trim(), facts: sentFacts(facts, checkLeft), text: joinHeading({ ...split, after: sections.text }) },
        over: from.text,
      },
      { onSuccess: (isSaved) => { if (isSaved) done(keeping.place === place ? undefined : keeping.place); } },
    );
  };
  return (
    <form
      data-testid="entry-form"
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="md">
        {changedSince && <ChangedSince now={text} onTheirs={startAgain} onMine={keepMine} />}
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
          <Stack gap="sm">
            <TextInput label={t("form.title")} value={title} readOnly={send.isPending} onChange={(event) => { setTitle(event.currentTarget.value); }} required error={untitled ? t("form.titleNeeded") : undefined} dir="auto" />
            <TextInput label={t("form.description")} value={description} readOnly={send.isPending} onChange={(event) => { setDescription(event.currentTarget.value); }} dir="auto" />
            {asked.map((name) => (
              <FactField
                key={name}
                name={name}
                value={factValue(name)}
                saved={savedFact(name)}
                options={options?.(name) ?? null}
                error={pressed && halfCheck && checkMissing.includes(name) ? t("form.halfCheck") : undefined}
                onChange={(next) => { setFacts((current) => ({ ...current, [name]: next })); }}
              />
            ))}
            {/* An entry kept for one project is saved where it is. */}
            {own !== CATALOG_SCOPES.team && (
              <>
                <KeepFor keeping={keeping} />
                {hasItsOwn && <Alert color="orange" variant="light" role="status">{t("keep.hasItsOwn")}</Alert>}
                {own === null && (
                  <Text size="xs" c="dimmed">
                    {t("form.copyNote")}
                  </Text>
                )}
              </>
            )}
          </Stack>
          <SectionsEditor edited={sections} intro={intro} checked={pressed} locked={send.isPending} />
        </SimpleGrid>
        <DialogFooter note={<Refusal error={send.error} />}>
          <Button variant="default" onClick={() => { done(); }} disabled={send.isPending}>
            {t("form.cancel")}
          </Button>
          <Button type="submit" loading={send.isPending} disabled={changedSince || hasItsOwn || !keeping.ready}>
            {t("form.save")}
          </Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};
