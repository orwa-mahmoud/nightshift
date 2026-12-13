import { ACTION_KINDS } from "@contracts/catalog";
import type { Catalog, CatalogChange, CatalogEntry, CatalogProblem, CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { ERROR_CODES } from "@contracts/api";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ActionIcon, Alert, Badge, Button, Chip, Collapse, Group, Menu, Paper, SimpleGrid, Stack, Switch, Text, TextInput, UnstyledButton } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { textArgument } from "@shared/catalog/catalog";
import { useAction } from "@shared/catalog/context";
import { useViewParam } from "@shared/hooks/use-view-param";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { withKeys } from "@shared/ui/keys";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconChevronDown, IconChevronRight, IconDots, IconFolder, IconPlus, IconSearch } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { changeCatalog, useCatalogChange, useCatalogs } from "./api";
import type { Ask } from "./ChangeDialog";
import { ChangeDialog } from "./ChangeDialog";
import { EntryView, SourceBadge, useFactWords } from "./EntryView";
import { Refusal } from "./Refusal";
import type { FolderNode, TreeFilter } from "./tree";
import { buildTree, entriesUnder, parentOf, readingList } from "./tree";
import { CATALOG_NAMES, isCatalogName } from "./words";
import { InlineText } from "@shared/markdown/InlineText";

const ICON = 16;

/** The scope that can rename, move or delete a folder: one the team or the person holds and Nightshift does not ship. */
const folderScope = (heldBy: readonly CatalogSource[]): CatalogScope | null => {
  if (heldBy.includes(CATALOG_SOURCES.shipped) || heldBy.includes(CATALOG_SOURCES.folder)) return null;
  if (heldBy.includes(CATALOG_SOURCES.team)) return CATALOG_SCOPES.team;
  return heldBy.includes(CATALOG_SOURCES.person) ? CATALOG_SCOPES.person : null;
};

/** One entry as a card: what it is for, when to use it and what it checks or collects. */
const EntryCard = ({ entry, onOpen }: Readonly<{ entry: CatalogEntry; onOpen: (key: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  return (
    <Paper withBorder radius="md" p="sm" component="article" data-testid="catalog-card" data-key={entry.key} style={{ opacity: entry.hiddenFor.length > 0 ? 0.6 : 1 }}>
      <UnstyledButton onClick={() => { onOpen(entry.key); }} aria-label={t("card.open", { title: entry.title })} w="100%">
        <Stack gap={6}>
          <Group gap="xs" wrap="nowrap" justify="space-between" align="flex-start">
            <Text fw={600} size="sm" style={{ overflowWrap: "anywhere" }}>
              <InlineText text={entry.title} />
            </Text>
            <SourceBadge entry={entry} />
          </Group>
          {entry.description !== "" && (
            <Text size="sm" lineClamp={2}>
              {entry.description}
            </Text>
          )}
          {entry.when !== "" && (
            <Text size="xs" c="dimmed" lineClamp={3}>
              {t("card.when")}: {entry.when}
            </Text>
          )}
          {(entry.facts.length > 0 || entry.hiddenFor.length > 0) && (
            <Group gap={4} wrap="wrap">
              {entry.facts.map((fact) => (
                <Badge key={fact.name} size="xs" variant="default" tt="none">
                  {words.name(fact.name)}: {words.value(fact.value)}
                </Badge>
              ))}
              {entry.hiddenFor.map((scope) => (
                <Badge key={scope} size="xs" variant="outline" color="orange">
                  {t(`hiddenFor.${scope}`)}
                </Badge>
              ))}
            </Group>
          )}
        </Stack>
      </UnstyledButton>
    </Paper>
  );
};

interface FolderProps {
  readonly node: FolderNode;
  readonly expanded: (key: string) => boolean;
  readonly onToggle: (key: string) => void;
  readonly onOpen: (key: string) => void;
  readonly onAsk: (ask: Ask) => void;
  readonly onHide: (key: string, scope: CatalogScope, hide: boolean) => void;
}

/** One folder of the tree: its name and what it holds, opened and closed by its header. */
const FolderBlock = ({ node, expanded, onToggle, onOpen, onAsk, onHide }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const group = node.group;
  const open = expanded(node.key);
  const scope = group === null ? null : folderScope(group.heldBy);
  const title = group?.title ?? node.key;
  const count = entriesUnder(node).length;
  return (
    <Stack gap="xs" data-testid="catalog-folder" data-key={node.key}>
      <Group gap="xs" wrap="nowrap">
        <UnstyledButton onClick={() => { onToggle(node.key); }} aria-expanded={open} style={{ flex: 1, minWidth: 0 }} data-testid="folder-toggle">
          <Group gap="xs" wrap="nowrap">
            {open ? <IconChevronDown size={ICON} /> : <IconChevronRight size={ICON} />}
            <IconFolder size={ICON} color="var(--mantine-primary-color-filled)" />
            <Text fw={600} size="sm">
              {title}
            </Text>
            <Text size="xs" c="dimmed" truncate style={{ flex: 1, minWidth: 0 }}>
              {group?.description ?? ""}
            </Text>
            {(group?.hiddenFor ?? []).map((hiddenScope) => (
              <Badge key={hiddenScope} size="xs" variant="outline" color="orange">
                {t(`hiddenFor.${hiddenScope}`)}
              </Badge>
            ))}
            <Badge size="xs" variant="default" tt="none">
              {t("count", { count })}
            </Badge>
          </Group>
        </UnstyledButton>
        <Menu position="bottom-end" withinPortal>
          <Menu.Target>
            <ActionIcon variant="subtle" color="gray" aria-label={t("folder.actions", { title })}>
              <IconDots size={ICON} />
            </ActionIcon>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item onClick={() => { onAsk({ kind: "newEntry", inside: node.key }); }}>{t("folder.newInside")}</Menu.Item>
            <Menu.Item onClick={() => { onAsk({ kind: "newFolder", inside: node.key }); }}>{t("folder.newFolderInside")}</Menu.Item>
            {group !== null && scope !== null && <Menu.Item onClick={() => { onAsk({ kind: "moveFolder", group, scope }); }}>{t("folder.rename")}</Menu.Item>}
            {Object.values(CATALOG_SCOPES).map((hideScope) => {
              const hidden = group?.hiddenFor.includes(hideScope) ?? false;
              return (
                <Menu.Item key={hideScope} onClick={() => { onHide(node.key, hideScope, !hidden); }}>
                  {t(hidden ? "folder.show" : "folder.hide")}: {t(`scopes.${hideScope}`)}
                </Menu.Item>
              );
            })}
            {group !== null && scope !== null && (
              <Menu.Item color="red" onClick={() => { onAsk({ kind: "deleteFolder", group, scope }); }}>
                {t("folder.delete")}
              </Menu.Item>
            )}
            {scope === null && <Menu.Label maw={260}>{t("folder.shippedNote")}</Menu.Label>}
          </Menu.Dropdown>
        </Menu>
      </Group>
      <Collapse expanded={open}>
        <Stack gap="sm" ps="lg" style={{ borderInlineStart: "1px solid var(--mantine-color-default-border)" }}>
          <FolderContents node={node} expanded={expanded} onToggle={onToggle} onOpen={onOpen} onAsk={onAsk} onHide={onHide} />
        </Stack>
      </Collapse>
    </Stack>
  );
};

/** What a folder holds: its entries as cards, then its own folders. */
const FolderContents = ({ node, ...rest }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (node.entries.length === 0 && node.folders.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("filter.empty")}
      </Text>
    );
  }
  return (
    <>
      {node.entries.length > 0 && (
        <SimpleGrid cols={{ base: 1, sm: 2, lg: 3 }} spacing="sm">
          {node.entries.map((entry) => (
            <EntryCard key={entry.key} entry={entry} onOpen={rest.onOpen} />
          ))}
        </SimpleGrid>
      )}
      {node.folders.map((child) => (
        <FolderBlock key={child.key} node={child} {...rest} />
      ))}
    </>
  );
};

/** The entries the plugin could not read, each with what is wrong and where. */
const Problems = ({ problems, onOpen }: Readonly<{ problems: readonly CatalogProblem[]; onOpen: (key: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const brokenKeys = [...new Set(problems.flatMap((problem) => (problem.key === null ? [] : [problem.key])))];
  if (problems.length === 0) return null;
  return (
    <Alert color="orange" variant="light" title={brokenKeys.length > 0 ? t("problems.title", { count: brokenKeys.length }) : undefined} data-testid="catalog-problems">
      <Stack gap={6}>
        {withKeys(problems, (problem) => `${problem.location ?? problem.key ?? ""} ${String(problem.line)} ${problem.text}`).map(({ key, item: problem }) => (
          <Group key={key} gap="xs" wrap="wrap" data-testid="catalog-problem-row">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <span dir="ltr">{problem.location ?? problem.key ?? ""}</span>
              {problem.line === null ? "" : ` · ${t("problems.line", { line: problem.line })}`}: {problem.text}
            </Text>
            {problem.key !== null && (
              <Button size="compact-xs" variant="subtle" onClick={() => { if (problem.key !== null) onOpen(problem.key); }}>
                {t("problems.open")}
              </Button>
            )}
          </Group>
        ))}
      </Stack>
    </Alert>
  );
};

/** Lets an agent browse and shape the catalogs through the app's actions, as the page does. */
const useCatalogActions = (projectId: string, catalogs: readonly Catalog[], show: (name: string) => void, open: (key: string | null) => void): void => {
  const queryClient = useQueryClient();
  const names = catalogs.map((catalog) => catalog.name);
  const nameField = { type: "string", enum: names.length === 0 ? [""] : names, description: "The catalog: shifts, evidence, gates or edge-cases." } as const;
  const scopeField = { type: "string", enum: Object.values(CATALOG_SCOPES), description: "Whose catalog the change writes: the team's, in the project, or the person's own (me)." } as const;
  const keyField = { type: "string", description: "The entry's or folder's key: its path in the catalog, such as languages/php/laravel." } as const;
  const run = async (catalog: string, change: CatalogChange) => {
    const result = await changeCatalog(projectId, catalog, change);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.catalogs(projectId) });
    return result;
  };
  const optional = (args: Readonly<Record<string, unknown>>, name: string) => (typeof args[name] === "string" && args[name] !== "" ? { [name]: args[name] } : {});
  const deps = [projectId, names.join("|")];
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.list",
        kind: ACTION_KINDS.read,
        description: "List one catalog of the open project: every entry with its key, title, what it is for, its source (shipped, team, person) and whether it is hidden, and every folder.",
        arguments: { type: "object", properties: { catalog: nameField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const found = catalogs.find((catalog) => catalog.name === args.catalog);
        if (found === undefined) throw new Error(`no catalog ${String(args.catalog)}`);
        return {
          entries: found.entries.map((entry) => ({ key: entry.key, title: entry.title, description: entry.description, source: entry.source, hiddenFor: entry.hiddenFor })),
          folders: found.groups.map((group) => ({ key: group.key, title: group.title, heldBy: group.heldBy })),
          problems: found.problems,
        };
      },
    }),
    [...deps, catalogs],
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.open",
        kind: ACTION_KINDS.navigate,
        description: "Show one catalog of the open project and, with a key, open that entry in the full view.",
        arguments: { type: "object", properties: { catalog: nameField, key: keyField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        show(textArgument(args.catalog));
        open(typeof args.key === "string" && args.key !== "" ? args.key : null);
      },
    }),
    deps,
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.change",
        kind: ACTION_KINDS.write,
        description:
          "Change a catalog of the open project through ns catalog: make a folder, move or rename an entry or a folder, copy the entry in force into the team's or the person's catalog, start a new entry from the template, save an entry's text (checked first), hide or show an entry, or put a shift entry's ready item into a plan (use).",
        arguments: {
          type: "object",
          properties: {
            catalog: nameField,
            action: { type: "string", enum: Object.values(CATALOG_ACTIONS).filter((action) => action !== CATALOG_ACTIONS.remove), description: "The change to make." },
            scope: scopeField,
            key: keyField,
            to: { type: "string", description: "move, copy: the key it goes to." },
            folder: { type: "boolean", description: "move: the key names a folder." },
            title: { type: "string", description: "folder, save: the heading's title." },
            description: { type: "string", description: "folder, save: the words after the title." },
            text: { type: "string", description: "save: the entry's whole Markdown text." },
            plan: { type: "string", description: "use: the plan that takes the item." },
          },
          required: ["catalog", "action", "scope", "key"],
          additionalProperties: false,
        },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const action = Object.values(CATALOG_ACTIONS).find((candidate) => candidate === args.action && candidate !== CATALOG_ACTIONS.remove);
        const scope = Object.values(CATALOG_SCOPES).find((candidate) => candidate === args.scope);
        if (action === undefined || scope === undefined) throw new Error("the change names no action or scope this catalog takes");
        return run(textArgument(args.catalog), {
          action,
          scope,
          key: textArgument(args.key),
          ...optional(args, "to"),
          ...optional(args, "title"),
          ...optional(args, "description"),
          ...optional(args, "text"),
          ...optional(args, "plan"),
          ...(args.folder === true ? { folder: true } : {}),
        });
      },
    }),
    deps,
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.delete",
        kind: ACTION_KINDS.destructive,
        description: "Delete the team's or the person's entry at a key, or an empty folder. An entry that ships with Nightshift cannot be deleted: hide it with catalogs.change.",
        arguments: {
          type: "object",
          properties: { catalog: nameField, scope: scopeField, key: keyField, folder: { type: "boolean", description: "The key names a folder." } },
          required: ["catalog", "scope", "key"],
          additionalProperties: false,
        },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const scope = Object.values(CATALOG_SCOPES).find((candidate) => candidate === args.scope);
        if (scope === undefined) throw new Error("the scope is team or me");
        return run(textArgument(args.catalog), { action: CATALOG_ACTIONS.remove, scope, key: textArgument(args.key), ...(args.folder === true ? { folder: true } : {}) });
      },
    }),
    deps,
  );
};

/**
 * A project's catalogs: shifts, evidence, gates and edge cases, each as its tree of folders and
 * entry cards from the three places it is read from. Search and filters reach every level; an
 * entry opens in the full view; every change is made by `ns catalog`.
 */
export const CatalogsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogs = useCatalogs(projectId);
  const all = catalogs.data?.catalogs ?? [];
  const names = all.length === 0 ? [...CATALOG_NAMES] : all.map((candidate) => candidate.name);
  const [name, showCatalog] = useViewParam<string>("catalog", names);
  const catalog = all.find((candidate) => candidate.name === name);
  const [text, setText] = useState("");
  const [sources, setSources] = useState<CatalogSource[]>([]);
  const [showHidden, setShowHidden] = useState(false);
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const send = useCatalogChange(projectId, name);
  const filter = useMemo<TreeFilter>(() => ({ text, sources, showHidden }), [text, sources, showHidden]);
  const root = useMemo(() => (catalog === undefined ? null : buildTree(catalog, filter)), [catalog, filter]);
  const searching = text.trim() !== "";
  const show = (next: string) => {
    setOpenKey(null);
    showCatalog(next);
  };
  useCatalogActions(projectId, all, show, setOpenKey);

  const reading = useMemo<readonly RecordEntry[]>(() => {
    if (catalog === undefined || root === null || openKey === null) return [];
    const listed = readingList(root, filter, openKey);
    // An entry outside the list (a broken one, or one the filter no longer shows) still opens, alone.
    const keys = listed.some((entry) => entry.key === openKey) ? listed.map((entry) => ({ key: entry.key, title: entry.title, team: entry.source === CATALOG_SOURCES.team, location: entry.location })) : [{ key: openKey, title: openKey, team: false, location: "" }];
    return keys.map((entry) => ({
      key: entry.key,
      title: entry.title,
      filePath: entry.team ? entry.location : null,
      render: () => <EntryView projectId={projectId} catalog={catalog} entryKey={entry.key} onAsk={setAsk} />,
    }));
  }, [catalog, root, filter, openKey, projectId]);

  const toggle = (key: string) => {
    setOpened((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };
  const done = (made: Ask, key: string | null) => {
    setAsk(null);
    if (made.kind === "deleteEntry") setOpenKey(null);
    if ((made.kind === "moveEntry" || made.kind === "copy" || made.kind === "newEntry") && key !== null) {
      setOpened((current) => new Set([...current, ...ancestors(key)]));
      setOpenKey(key);
    }
    if (made.kind === "newFolder" && key !== null) setOpened((current) => new Set([...current, ...ancestors(key), key]));
  };
  const pluginMissing = catalogs.error instanceof ApiError && catalogs.error.code === ERROR_CODES.pluginMissing;

  return (
    <Stack gap="md">
      <QueryState isPending={catalogs.isPending} error={catalogs.error} hasData={catalogs.data !== undefined} onRetry={() => void catalogs.refetch()} {...(pluginMissing ? { failureMessage: t("pluginMissing") } : {})}>
        <Group gap="sm" wrap="wrap" justify="space-between" align="flex-end">
          <ViewSwitch label={t("title")} value={name} onChange={show} options={names.map((value) => ({ value, label: isCatalogName(value) ? t(`names.${value}`) : value }))} />
          <Menu position="bottom-end" withinPortal>
            <Menu.Target>
              <Button size="xs" variant="light" leftSection={<IconPlus size={14} />}>
                {t("add.menu")}
              </Button>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Item onClick={() => { setAsk({ kind: "newEntry", inside: "" }); }}>{t("add.entry")}</Menu.Item>
              <Menu.Item onClick={() => { setAsk({ kind: "newFolder", inside: "" }); }}>{t("add.folder")}</Menu.Item>
            </Menu.Dropdown>
          </Menu>
        </Group>
        {isCatalogName(name) && (
          <Text size="sm" c="dimmed">
            {t(`about.${name}`)}
          </Text>
        )}
        <Group gap="md" wrap="wrap" align="flex-end">
          <TextInput
            aria-label={t("filter.search")}
            placeholder={t("filter.search")}
            leftSection={<IconSearch size={14} />}
            value={text}
            onChange={(event) => { setText(event.currentTarget.value); }}
            style={{ flex: 1, minWidth: 220 }}
          />
          <Chip.Group multiple value={sources} onChange={(values) => { setSources(Object.values(CATALOG_SOURCES).filter((source) => values.includes(source))); }}>
            <Group gap={6} aria-label={t("filter.sources")} role="group">
              {[CATALOG_SOURCES.shipped, CATALOG_SOURCES.team, CATALOG_SOURCES.person].map((source) => (
                <Chip key={source} value={source} size="xs" variant="outline">
                  {t(`sources.${source}`)}
                </Chip>
              ))}
            </Group>
          </Chip.Group>
          <Switch size="sm" label={t("filter.hidden")} checked={showHidden} onChange={(event) => { setShowHidden(event.currentTarget.checked); }} />
        </Group>
        <Refusal error={send.error} />
        {catalog !== undefined && root !== null && (
          <Stack gap="md" data-testid="catalog-tree" data-catalog={catalog.name}>
            <Problems problems={catalog.problems} onOpen={setOpenKey} />
            {root.entries.length === 0 && root.folders.length === 0 ? (
              <StateView state={{ kind: "empty", message: t("filter.none") }} />
            ) : (
              <FolderContents
                node={root}
                expanded={(key) => searching || opened.has(key)}
                onToggle={toggle}
                onOpen={setOpenKey}
                onAsk={setAsk}
                onHide={(key, scope, hide) => { send.mutate({ action: hide ? CATALOG_ACTIONS.hide : CATALOG_ACTIONS.show, scope, key }); }}
              />
            )}
          </Stack>
        )}
      </QueryState>
      <RecordReader projectId={projectId} entries={reading} openKey={openKey} onOpen={setOpenKey} surface={READER_SURFACES.full} />
      {ask !== null && catalog !== undefined && <ChangeDialog projectId={projectId} catalog={catalog} ask={ask} onClose={() => { setAsk(null); }} onDone={done} />}
    </Stack>
  );
};

/** Every folder above `key`, nearest last. */
const ancestors = (key: string): readonly string[] => {
  const above = parentOf(key);
  return above === "" ? [] : [...ancestors(above), above];
};
