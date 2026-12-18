import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SOURCES } from "@contracts/catalogs";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Alert, Badge, Button, Code, ColorInput, Group, List, Menu, Select, SimpleGrid, Stack, Switch, Text, Textarea, TextInput, ThemeIcon, useMantineTheme } from "@mantine/core";
import { pluginHost, useAgents } from "@shared/agents/use-agents";
import { sendMessage, startSession } from "@shared/chat/api";
import { useChatPanel } from "@shared/chat/panel";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import { withKeys } from "@shared/ui/keys";
import { QueryState } from "@shared/ui/QueryState";
import { IconClipboardPlus, IconCopy, IconEye, IconEyeOff, IconFolderSymlink, IconPencil, IconPlus, IconSparkles, IconTrash, IconX } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogChange, useCatalogEntry } from "./api";
import type { Ask } from "./ChangeDialog";
import { Refusal } from "./Refusal";
import classes from "./catalogs.module.css";
import { COLOUR_FACT, kindColour, kindIcon, ownColour } from "./kinds";
import { type EntryParts, fencedBlock, joinSections, splitSections } from "./sections";
import { type CatalogPlace, DEFAULT_SCOPE, joinHeading, scopeOf, scopesFor, splitHeading } from "./tree";
import { choicesOf, isFactChoice, isFactName } from "./words";
import { ScopeSelect } from "./ScopeSelect";

const ICON = 14;

/** The badge that says where an entry comes from. */
export const SourceBadge = ({ entry }: Readonly<{ entry: Pick<CatalogEntry, "source" | "sourceLabel"> }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const colours = { [CATALOG_SOURCES.shipped]: "gray", [CATALOG_SOURCES.team]: "blue", [CATALOG_SOURCES.person]: "grape", [CATALOG_SOURCES.folder]: "teal" } as const;
  return (
    <Badge size="xs" variant="light" color={colours[entry.source]} title={t(`sourceHelp.${entry.source}`, { name: entry.sourceLabel ?? "" })} data-testid="entry-source" data-source={entry.source}>
      {t(`sources.${entry.source}`)}
    </Badge>
  );
};

/** The words at the start of a description that repeat the ending its facts already show, as in `finite — …`. */
const ENDING_LEAD = /^(finite|open-ended)\s+—\s+/i;

/** What an entry is for, without an ending the badge beside it already says. */
export const withoutEnding = (entry: Pick<CatalogEntry, "description" | "facts">): string =>
  entry.facts.some((fact) => fact.name === "ending") ? entry.description.replace(ENDING_LEAD, "") : entry.description;

/** A fact's name and value in the person's words; one the page has no words for shows as written. */
export const useFactWords = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return {
    name: (name: string): string => (isFactName(name) ? t(`facts.${name}`) : name),
    value: (value: string): string => (isFactChoice(value) ? t(`factValues.${value}`) : value),
  };
};

/** Catalog entries are wrapped in their source; read here, their lines flow as paragraphs. */
const PROSE: BlockContext = { softBreaks: true };

/** The picture of the entry's kind, beside its badges. */
const KindMark = ({ name, entry }: Readonly<{ name: string; entry: CatalogEntry }>) => {
  const KindIcon = kindIcon(name);
  return (
    <ThemeIcon size={26} radius="md" variant="light" color={ownColour(entry) ?? kindColour(name)} aria-hidden>
      <KindIcon size={14} />
    </ThemeIcon>
  );
};

/**
 * The entry's text read as a page: each section as its own part, under its own heading. A shift's
 * ready item shows as it lands in a plan, and a receipt template says how to put it in force.
 */
const EntrySections = ({ catalog, text, location }: Readonly<{ catalog: Catalog; text: string; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const parts = splitSections(text);
  return (
    <Stack gap="md" data-testid="entry-text">
      {parts.intro.trim() !== "" && <Blocks blocks={parseBlocks(parts.intro)} context={PROSE} />}
      {parts.sections.map((section) => {
        const item = catalog.ready ? fencedBlock(section.body) : null;
        return (
          <RecordPart key={section.heading} title={section.heading} part="section">
            {item === null ? (
              <Blocks blocks={parseBlocks(section.body)} context={PROSE} />
            ) : (
              <Stack gap="xs">
                <Text size="xs" c="dimmed" fw={600} tt="uppercase">
                  {t("entry.preview")}
                </Text>
                <div className={classes.preview} data-testid="entry-preview">
                  <Blocks blocks={parseBlocks(item)} context={PROSE} />
                </div>
              </Stack>
            )}
          </RecordPart>
        );
      })}
      {catalog.name === "receipts" && (
        <Alert variant="light" color="indigo" data-testid="entry-receipt-use">
          <Text size="sm">{t("entry.receiptUse")}</Text>
          <Code dir="ltr" mt={6} block style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {`"receipts": { "templatePath": "${location}" }`}
          </Code>
        </Alert>
      )}
    </Stack>
  );
};

/** The colours offered for a label; any other can be picked. */
const COLOURS = ["#fa5252", "#fd7e14", "#fab005", "#40c057", "#12b886", "#15aabf", "#228be6", "#4c6ef5", "#7950f2", "#be4bdb", "#e64980", "#868e96"];

/** The sections while they are edited, each with an id that stays with it as others come and go. */
interface EditedParts extends EntryParts {
  readonly sections: readonly (EntryParts["sections"][number] & { readonly id: number })[];
}

const withIds = (parts: EntryParts): EditedParts => ({ ...parts, sections: parts.sections.map((section, id) => ({ ...section, id })) });

const nextId = (parts: EditedParts): number => Math.max(-1, ...parts.sections.map((section) => section.id)) + 1;

interface FormProps {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entry: CatalogEntry;
  readonly text: string;
  readonly onDone: () => void;
}

/** An entry open for editing in place: its fields as a form, its text beside them. Saving checks it first. */
const EntryForm = ({ place, catalog, entry, text, onDone }: Readonly<FormProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const theme = useMantineTheme();
  const send = useCatalogChange(place, catalog.name);
  const own = scopeOf(entry.source);
  const [split] = useState(() => splitHeading(text));
  const [title, setTitle] = useState(entry.title);
  const [description, setDescription] = useState(entry.description);
  const [parts, setParts] = useState<EditedParts>(() => withIds(splitSections(split.after)));
  const [raw, setRaw] = useState<string | null>(null);
  const body = raw ?? joinSections(parts);
  const setSection = (id: number, change: Partial<{ heading: string; body: string }>) => {
    setParts((current) => ({ ...current, sections: current.sections.map((section) => (section.id === id ? { ...section, ...change } : section)) }));
  };
  const showRaw = () => { setRaw(joinSections(parts)); };
  const showFields = () => {
    setParts(withIds(splitSections(raw ?? "")));
    setRaw(null);
  };
  const removeSection = (id: number) => {
    setParts((current) => ({ ...current, sections: current.sections.filter((each) => each.id !== id) }));
  };
  const scopes = scopesFor(place);
  const [scope, setScope] = useState<CatalogScope>(own ?? DEFAULT_SCOPE);
  const [facts, setFacts] = useState<Readonly<Record<string, string>>>(() => Object.fromEntries(entry.facts.map((fact) => [fact.name, fact.value])));
  const save = () => {
    send.mutate(
      { action: CATALOG_ACTIONS.save, scope, key: entry.key, title: title.trim(), description: description.trim(), facts, text: joinHeading({ before: split.before, after: body }, title.trim()) },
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
            {catalog.factNames.map((name) => {
              const choices = choicesOf(name);
              const value = facts[name] ?? "";
              const set = (next: string) => { setFacts({ ...facts, [name]: next }); };
              if (name === COLOUR_FACT) return <ColorInput key={name} label={words.name(name)} value={theme.colors[value]?.[6] ?? value} onChange={set} format="hex" swatches={COLOURS} swatchesPerRow={6} />;
              return choices === null ? (
                <TextInput key={name} label={words.name(name)} value={value} onChange={(event) => { set(event.currentTarget.value); }} dir="ltr" />
              ) : (
                <Select key={name} label={words.name(name)} value={value === "" ? null : value} onChange={(next) => { set(next ?? ""); }} data={choices.map((choice) => ({ value: choice, label: words.value(choice) }))} placeholder={t("form.keep")} clearable />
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
          <Stack gap="sm" data-testid="entry-sections">
            <Group justify="space-between" wrap="nowrap">
              <Text fw={600} size="sm">
                {t("editor.sections")}
              </Text>
              <Switch size="sm" label={t("editor.raw")} checked={raw !== null} onChange={(event) => { if (event.currentTarget.checked) showRaw(); else showFields(); }} />
            </Group>
            {raw === null ? (
              <>
                {parts.intro.trim() !== "" && (
                  <Textarea label={t("editor.intro")} value={parts.intro} onChange={(event) => { const intro = event.currentTarget.value; setParts((current) => ({ ...current, intro })); }} autosize minRows={2} />
                )}
                {parts.sections.map((section) => (
                  <div key={section.id} className={classes.section} data-testid="entry-section">
                    <Group gap="xs" wrap="nowrap">
                      <TextInput aria-label={t("editor.heading")} placeholder={t("editor.heading")} value={section.heading} onChange={(event) => { setSection(section.id, { heading: event.currentTarget.value }); }} style={{ flex: 1 }} fw={600} />
                      <ActionIcon variant="subtle" color="red" aria-label={t("editor.removeSection", { heading: section.heading })} onClick={() => { removeSection(section.id); }}>
                        <IconX size={ICON} />
                      </ActionIcon>
                    </Group>
                    <Textarea aria-label={t("editor.body", { heading: section.heading })} value={section.body} onChange={(event) => { setSection(section.id, { body: event.currentTarget.value }); }} autosize minRows={3} />
                  </div>
                ))}
                <Group>
                  <Button size="compact-sm" variant="light" leftSection={<IconPlus size={ICON} />} onClick={() => { setParts((current) => ({ ...current, sections: [...current.sections, { id: nextId(current), heading: "", body: "\n" }] })); }}>
                    {t("editor.addSection")}
                  </Button>
                </Group>
              </>
            ) : (
              <Textarea aria-label={t("form.text")} value={raw} onChange={(event) => { setRaw(event.currentTarget.value); }} autosize minRows={14} dir="ltr" styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: "var(--mantine-font-size-sm)" } }} />
            )}
          </Stack>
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

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entryKey: string;
  /** Asks the page for a change that needs a question first: a move, a copy, a plan, a delete. */
  readonly onAsk: (ask: Ask) => void;
}

/**
 * One catalog entry, open: where it comes from, what Nightshift reads from it, its text laid out,
 * and everything the person can do with it. Edit turns the same view into a form.
 */
export const EntryView = ({ place, catalog, entryKey, onAsk }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const detail = useCatalogEntry(place, catalog.name, entryKey);
  const send = useCatalogChange(place, catalog.name);
  const panel = useChatPanel();
  const { agents } = useAgents();
  const [editing, setEditing] = useState(false);
  const [notice, setNotice] = useState<"huntStarted" | "needsAgent" | null>(null);
  const hunt = useMutation({
    mutationFn: async () => {
      const host = pluginHost(agents);
      if (host === null) return "needsAgent" as const;
      // With no project the planning session asks which project the hunt is for.
      const session = await startSession({ host, purpose: SESSION_PURPOSES.plan, ...(place === null ? {} : { projectId: place }) });
      await sendMessage(session.id, t("hunt.message", { key: entryKey }));
      panel.open({ sessionId: session.id });
      return "huntStarted" as const;
    },
    onSuccess: setNotice,
  });
  const entry = detail.data?.entry;
  const own = entry === undefined ? null : scopeOf(entry.source);
  const broken = (detail.data?.problems.length ?? 0) > 0;
  const toggleHidden = (scope: CatalogScope) => {
    if (entry === undefined) return;
    send.mutate({ action: entry.hiddenFor.includes(scope) ? CATALOG_ACTIONS.show : CATALOG_ACTIONS.hide, scope, key: entry.key }, { onSuccess: () => void detail.refetch() });
  };

  return (
    <QueryState isPending={detail.isPending} error={detail.error} hasData={detail.data !== undefined} onRetry={() => void detail.refetch()} failureMessage={t("entry.failed")}>
      {entry !== undefined && detail.data !== undefined && (
        <Stack gap="md" data-testid="catalog-entry" data-key={entry.key}>
          <Group gap="xs" wrap="wrap">
            <KindMark name={catalog.name} entry={entry} />
            <SourceBadge entry={entry} />
            {entry.replaced.length > 0 && (
              <Badge size="xs" variant="outline" color="gray">
                {t("replaces", { sources: entry.replaced.map((source) => t(`sources.${source}`)).join(", ") })}
              </Badge>
            )}
            {entry.hiddenFor.map((scope) => (
              <Badge key={scope} size="xs" variant="outline" color="orange" data-testid="entry-hidden">
                {t(`hiddenFor.${scope}`)}
              </Badge>
            ))}
            <Code dir="ltr">{entry.key}</Code>
          </Group>
          {entry.description !== "" && <Text size="md">{withoutEnding(entry)}</Text>}
          {broken && (
            <Alert color="orange" variant="light" role="alert" data-testid="entry-problems">
              <Text size="sm">{t("problems.inEntry")}</Text>
              <List size="sm" mt="xs">
                {withKeys(detail.data.problems, (problem) => `${String(problem.line)} ${problem.text}`).map(({ key, item: problem }) => (
                  <List.Item key={key}>
                    {problem.line === null ? t("problems.whole") : t("problems.line", { line: problem.line })}: {problem.text}
                  </List.Item>
                ))}
              </List>
            </Alert>
          )}
          {!editing && (
            <Group gap="xs" wrap="wrap" data-testid="entry-actions">
              <Button size="compact-sm" variant="light" leftSection={<IconPencil size={ICON} />} onClick={() => { setEditing(true); }}>
                {t("entry.edit")}
              </Button>
              {!broken && (
                <Button size="compact-sm" variant="default" leftSection={<IconCopy size={ICON} />} onClick={() => { onAsk({ kind: "copy", entry }); }}>
                  {t("entry.copy")}
                </Button>
              )}
              {own !== null && (
                <Button size="compact-sm" variant="default" leftSection={<IconFolderSymlink size={ICON} />} onClick={() => { onAsk({ kind: "moveEntry", entry, scope: own }); }}>
                  {t("entry.move")}
                </Button>
              )}
              {!broken && (
                <Menu position="bottom-start" withinPortal>
                  <Menu.Target>
                    <Button size="compact-sm" variant="default" leftSection={entry.hiddenFor.length > 0 ? <IconEye size={ICON} /> : <IconEyeOff size={ICON} />} loading={send.isPending}>
                      {t(entry.hiddenFor.length > 0 ? "entry.show" : "entry.hide")}
                    </Button>
                  </Menu.Target>
                  <Menu.Dropdown>
                    {scopesFor(place).map((scope) => (
                      <Menu.Item key={scope} onClick={() => { toggleHidden(scope); }} data-testid={`entry-hide-${scope}`}>
                        {t(entry.hiddenFor.includes(scope) ? "entry.show" : "entry.hide")}: {t(`scopes.${scope}`)}
                      </Menu.Item>
                    ))}
                  </Menu.Dropdown>
                </Menu>
              )}
              {catalog.ready && !broken && (
                <>
                  <Button size="compact-sm" variant="default" leftSection={<IconClipboardPlus size={ICON} />} onClick={() => { onAsk({ kind: "use", entry }); }}>
                    {t("entry.use")}
                  </Button>
                  <Button size="compact-sm" variant="default" leftSection={<IconSparkles size={ICON} />} loading={hunt.isPending} onClick={() => { hunt.mutate(); }}>
                    {t("entry.hunt")}
                  </Button>
                </>
              )}
              <Button size="compact-sm" variant="subtle" color="red" leftSection={<IconTrash size={ICON} />} onClick={() => { onAsk({ kind: "deleteEntry", entry }); }}>
                {t("entry.delete")}
              </Button>
            </Group>
          )}
          <Refusal error={send.error ?? hunt.error} />
          {notice !== null && (
            <Alert color={notice === "needsAgent" ? "orange" : "teal"} variant="light" role="status">
              {t(`done.${notice}`)}
            </Alert>
          )}
          {editing ? (
            <EntryForm place={place} catalog={catalog} entry={entry} text={detail.data.text} onDone={() => { setEditing(false); void detail.refetch(); }} />
          ) : (
            <>
              {entry.facts.length > 0 && (
                <RecordPart title={t("facts.title")} part="facts">
                  <Group gap="xl" wrap="wrap">
                    {entry.facts.map((fact) => (
                      <Fact key={fact.name} label={words.name(fact.name)}>
                        {words.value(fact.value)}
                      </Fact>
                    ))}
                  </Group>
                </RecordPart>
              )}
              <EntrySections catalog={catalog} text={splitHeading(detail.data.text).after} location={entry.location} />
              <RecordPart title={t("entry.where")} part="where">
                <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>
                  {entry.location}
                </Code>
              </RecordPart>
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};
