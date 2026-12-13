import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Button, Code, Group, List, Menu, Select, SimpleGrid, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { useAgents } from "@shared/agents/use-agents";
import { sendMessage, startSession } from "@shared/chat/api";
import { useChatPanel } from "@shared/chat/panel";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import { withKeys } from "@shared/ui/keys";
import { QueryState } from "@shared/ui/QueryState";
import { IconClipboardPlus, IconCopy, IconEye, IconEyeOff, IconFolderSymlink, IconPencil, IconSparkles, IconTrash } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogChange, useCatalogEntry } from "./api";
import type { Ask } from "./ChangeDialog";
import { Refusal } from "./Refusal";
import { joinHeading, scopeOf, splitHeading } from "./tree";
import { choicesOf, isFactChoice, isFactName } from "./words";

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

/** A fact's name and value in the person's words; one the page has no words for shows as written. */
export const useFactWords = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return {
    name: (name: string): string => (isFactName(name) ? t(`facts.${name}`) : name),
    value: (value: string): string => (isFactChoice(value) ? t(`factValues.${value}`) : value),
  };
};

interface FormProps {
  readonly projectId: string;
  readonly catalog: Catalog;
  readonly entry: CatalogEntry;
  readonly text: string;
  readonly onDone: () => void;
}

/** An entry open for editing in place: its fields as a form, its text beside them. Saving checks it first. */
const EntryForm = ({ projectId, catalog, entry, text, onDone }: Readonly<FormProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const send = useCatalogChange(projectId, catalog.name);
  const own = scopeOf(entry.source);
  const [split] = useState(() => splitHeading(text));
  const [title, setTitle] = useState(entry.title);
  const [description, setDescription] = useState(entry.description);
  const [body, setBody] = useState(split.after);
  const [scope, setScope] = useState<CatalogScope>(own ?? CATALOG_SCOPES.team);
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
              return choices === null ? (
                <TextInput key={name} label={words.name(name)} value={value} onChange={(event) => { set(event.currentTarget.value); }} dir="ltr" />
              ) : (
                <Select key={name} label={words.name(name)} value={value === "" ? null : value} onChange={(next) => { set(next ?? ""); }} data={choices.map((choice) => ({ value: choice, label: words.value(choice) }))} placeholder={t("form.keep")} clearable />
              );
            })}
            {own === null ? (
              <>
                <Select
                  label={t("form.saveTo")}
                  value={scope}
                  onChange={(value) => { setScope(value === CATALOG_SCOPES.person ? CATALOG_SCOPES.person : CATALOG_SCOPES.team); }}
                  data={[
                    { value: CATALOG_SCOPES.team, label: t("scopes.team") },
                    { value: CATALOG_SCOPES.person, label: t("scopes.me") },
                  ]}
                  allowDeselect={false}
                />
                <Text size="xs" c="dimmed">
                  {t("form.copyNote")}
                </Text>
              </>
            ) : null}
          </Stack>
          <Textarea label={t("form.text")} value={body} onChange={(event) => { setBody(event.currentTarget.value); }} autosize minRows={12} dir="ltr" styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: "var(--mantine-font-size-sm)" } }} />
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
  readonly projectId: string;
  readonly catalog: Catalog;
  readonly entryKey: string;
  /** Asks the page for a change that needs a question first: a move, a copy, a plan, a delete. */
  readonly onAsk: (ask: Ask) => void;
}

/**
 * One catalog entry, open: where it comes from, what Nightshift reads from it, its text laid out,
 * and everything the person can do with it. Edit turns the same view into a form.
 */
export const EntryView = ({ projectId, catalog, entryKey, onAsk }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const detail = useCatalogEntry(projectId, catalog.name, entryKey);
  const send = useCatalogChange(projectId, catalog.name);
  const panel = useChatPanel();
  const { agents } = useAgents();
  const [editing, setEditing] = useState(false);
  const [notice, setNotice] = useState<"huntStarted" | "needsAgent" | null>(null);
  const hunt = useMutation({
    mutationFn: async () => {
      const host = agents.find((agent) => agent.installed && agent.plugin.installed)?.host;
      if (host === undefined) return "needsAgent" as const;
      const session = await startSession({ host, purpose: SESSION_PURPOSES.plan, projectId });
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
          {entry.description !== "" && <Text size="sm">{entry.description}</Text>}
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
                    {Object.values(CATALOG_SCOPES).map((scope) => (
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
            <EntryForm projectId={projectId} catalog={catalog} entry={entry} text={detail.data.text} onDone={() => { setEditing(false); void detail.refetch(); }} />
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
              <RecordPart title={t("entry.text")} part="text">
                <Blocks blocks={parseBlocks(splitHeading(detail.data.text).after)} />
              </RecordPart>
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
