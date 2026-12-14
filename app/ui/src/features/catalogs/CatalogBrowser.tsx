import { ACTION_KINDS } from "@contracts/catalog";
import type { Catalog, CatalogChange, CatalogEntry, CatalogProblem, CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ActionIcon, Alert, Badge, Button, Chip, Group, Menu, Paper, Select, Stack, Switch, Text, TextInput, ThemeIcon, Title, UnstyledButton } from "@mantine/core";
import { textArgument } from "@shared/catalog/catalog";
import { useAction } from "@shared/catalog/context";
import { InlineText } from "@shared/markdown/InlineText";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { withKeys } from "@shared/ui/keys";
import { StateView } from "@shared/ui/StateView";
import { IconChevronDown, IconChevronRight, IconClipboardPlus, IconDots, IconFolder, IconPlus, IconSearch } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { changeCatalog, useCatalogChange } from "./api";
import classes from "./catalogs.module.css";
import type { Ask } from "./ChangeDialog";
import { ChangeDialog } from "./ChangeDialog";
import { EntryView, SourceBadge, useFactWords, withoutEnding } from "./EntryView";
import { kindColour, kindIcon, typicalHours } from "./kinds";
import { Refusal } from "./Refusal";
import type { FolderNode, TreeFilter } from "./tree";
import { buildTree, entriesUnder, parentOf, readingList } from "./tree";
import { isCatalogName } from "./words";

const ICON = 16;

/** How a list of entries is ordered: by title, or by where each comes from, then title. */
const SORTS = ["name", "source"] as const;
type Sort = (typeof SORTS)[number];
const SOURCE_ORDER: readonly CatalogSource[] = [CATALOG_SOURCES.person, CATALOG_SOURCES.team, CATALOG_SOURCES.folder, CATALOG_SOURCES.shipped];
const sorted = (entries: readonly CatalogEntry[], sort: Sort): readonly CatalogEntry[] =>
  entries.toSorted((left, right) => (sort === "source" ? SOURCE_ORDER.indexOf(left.source) - SOURCE_ORDER.indexOf(right.source) : 0) || left.title.localeCompare(right.title));

/** The scope that can rename, move or delete a folder: one the team or the person holds and Nightshift does not ship. */
const folderScope = (heldBy: readonly CatalogSource[]): CatalogScope | null => {
  if (heldBy.includes(CATALOG_SOURCES.shipped) || heldBy.includes(CATALOG_SOURCES.folder)) return null;
  if (heldBy.includes(CATALOG_SOURCES.team)) return CATALOG_SCOPES.team;
  return heldBy.includes(CATALOG_SOURCES.person) ? CATALOG_SCOPES.person : null;
};

/**
 * One entry as a card: its kind, what it is for, when to use it, what Nightshift reads from it and
 * where it comes from, with the action that uses it. The title is the card's button.
 */
const EntryCard = ({ catalog, entry, onOpen, onAsk }: Readonly<{ catalog: Catalog; entry: CatalogEntry; onOpen: (catalog: string, key: string) => void; onAsk: (catalog: string, ask: Ask) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const KindIcon = kindIcon(catalog.name);
  const hours = typicalHours(entry.when);
  return (
    <Paper component="article" className={classes.card} data-hidden={entry.hiddenFor.length > 0} data-testid="catalog-card" data-key={entry.key} onClick={() => { onOpen(catalog.name, entry.key); }}>
      <Group gap="sm" wrap="nowrap" align="flex-start">
        <ThemeIcon size={34} radius="md" variant="light" color={kindColour(catalog.name)} aria-hidden>
          <KindIcon size={18} />
        </ThemeIcon>
        <Stack gap={2} style={{ flex: 1, minWidth: 0 }}>
          <Group gap="xs" wrap="nowrap" justify="space-between" align="flex-start">
            <UnstyledButton dir="auto" className={classes.cardTitle} onClick={(event) => { event.stopPropagation(); onOpen(catalog.name, entry.key); }} aria-label={t("card.open", { title: entry.title })}>
              <InlineText text={entry.title} />
            </UnstyledButton>
            <SourceBadge entry={entry} />
          </Group>
          {entry.description !== "" && (
            <Text size="sm" c="dimmed" lineClamp={2} dir="auto">
              <InlineText text={withoutEnding(entry)} />
            </Text>
          )}
        </Stack>
      </Group>
      {entry.when !== "" && (
        <Text size="sm" lineClamp={3} className={classes.when} dir="auto">
          <InlineText text={entry.when} />
        </Text>
      )}
      <Group gap={6} wrap="wrap" className={classes.cardFoot}>
        {entry.facts.map((fact) => (
          <Badge key={fact.name} size="sm" variant="light" color="gray" tt="none">
            {words.value(fact.value)}
          </Badge>
        ))}
        {hours !== null && (
          <Badge size="sm" variant="light" color="gray" tt="none">
            {t("card.hours", { hours })}
          </Badge>
        )}
        {entry.hiddenFor.map((scope) => (
          <Badge key={scope} size="sm" variant="outline" color="orange" tt="none">
            {t(`hiddenFor.${scope}`)}
          </Badge>
        ))}
        {catalog.ready && (
          <Button size="compact-sm" variant="light" ms="auto" leftSection={<IconClipboardPlus size={14} />} onClick={(event) => { event.stopPropagation(); onAsk(catalog.name, { kind: "use", entry }); }}>
            {t("card.use")}
          </Button>
        )}
      </Group>
    </Paper>
  );
};

/** Cards in a grid that fills the width it has. */
const CardGrid = ({ catalog, entries, sort, onOpen, onAsk }: Readonly<{ catalog: Catalog; entries: readonly CatalogEntry[]; sort: Sort; onOpen: (catalog: string, key: string) => void; onAsk: (catalog: string, ask: Ask) => void }>) => (
  <div className={classes.grid}>
    {sorted(entries, sort).map((entry) => (
      <EntryCard key={entry.key} catalog={catalog} entry={entry} onOpen={onOpen} onAsk={onAsk} />
    ))}
  </div>
);

interface FolderProps {
  readonly catalog: Catalog;
  readonly node: FolderNode;
  readonly depth: number;
  readonly sort: Sort;
  readonly folded: (key: string) => boolean;
  readonly onToggle: (key: string) => void;
  readonly onOpen: (catalog: string, key: string) => void;
  readonly onAsk: (catalog: string, ask: Ask) => void;
  readonly onHide: (key: string, scope: CatalogScope, hide: boolean) => void;
}

/** One folder as a section of the page: its name, what it is for and how much it holds, then its cards and its own folders. */
const FolderSection = ({ catalog, node, depth, sort, folded, onToggle, onOpen, onAsk, onHide }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const group = node.group;
  const open = !folded(node.key);
  const scope = group === null ? null : folderScope(group.heldBy);
  const title = group?.title ?? node.key;
  const count = entriesUnder(node).length;
  const ask = (made: Ask) => { onAsk(catalog.name, made); };
  return (
    <section className={classes.folder} data-depth={depth} data-testid="catalog-folder" data-key={node.key}>
      <Group gap="xs" wrap="nowrap" className={classes.folderHead}>
        <UnstyledButton onClick={() => { onToggle(node.key); }} aria-expanded={open} className={classes.folderToggle} data-testid="folder-toggle">
          <Group gap="xs" wrap="nowrap">
            {open ? <IconChevronDown size={ICON} /> : <IconChevronRight size={ICON} />}
            <IconFolder size={ICON} color="var(--mantine-primary-color-filled)" />
            <Title order={depth === 0 ? 3 : 4} size={depth === 0 ? "h5" : "h6"}>
              {title}
            </Title>
            <Badge size="sm" variant="light" color="gray" tt="none">
              {t("count", { count })}
            </Badge>
            {(group?.hiddenFor ?? []).map((hiddenScope) => (
              <Badge key={hiddenScope} size="sm" variant="outline" color="orange" tt="none">
                {t(`hiddenFor.${hiddenScope}`)}
              </Badge>
            ))}
          </Group>
          {group !== null && group.description !== "" && (
            <Text size="sm" c="dimmed" className={classes.folderAbout}>
              {group.description}
            </Text>
          )}
        </UnstyledButton>
        <Menu position="bottom-end" withinPortal>
          <Menu.Target>
            <ActionIcon variant="subtle" color="gray" aria-label={t("folder.actions", { title })}>
              <IconDots size={ICON} />
            </ActionIcon>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item onClick={() => { ask({ kind: "newEntry", inside: node.key }); }}>{t("folder.newInside")}</Menu.Item>
            <Menu.Item onClick={() => { ask({ kind: "newFolder", inside: node.key }); }}>{t("folder.newFolderInside")}</Menu.Item>
            {group !== null && scope !== null && <Menu.Item onClick={() => { ask({ kind: "moveFolder", group, scope }); }}>{t("folder.rename")}</Menu.Item>}
            {Object.values(CATALOG_SCOPES).map((hideScope) => {
              const hidden = group?.hiddenFor.includes(hideScope) ?? false;
              return (
                <Menu.Item key={hideScope} onClick={() => { onHide(node.key, hideScope, !hidden); }}>
                  {t(hidden ? "folder.show" : "folder.hide")}: {t(`scopes.${hideScope}`)}
                </Menu.Item>
              );
            })}
            {group !== null && scope !== null && (
              <Menu.Item color="red" onClick={() => { ask({ kind: "deleteFolder", group, scope }); }}>
                {t("folder.delete")}
              </Menu.Item>
            )}
            {scope === null && <Menu.Label maw={260}>{t("folder.shippedNote")}</Menu.Label>}
          </Menu.Dropdown>
        </Menu>
      </Group>
      {open && <FolderBody catalog={catalog} node={node} depth={depth} sort={sort} folded={folded} onToggle={onToggle} onOpen={onOpen} onAsk={onAsk} onHide={onHide} />}
    </section>
  );
};

/** What a folder holds: its entries as cards, then its own folders as sections. */
const FolderBody = ({ node, ...rest }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (node.entries.length === 0 && node.folders.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("filter.empty")}
      </Text>
    );
  }
  return (
    <Stack gap="md">
      {node.entries.length > 0 && <CardGrid catalog={rest.catalog} entries={node.entries} sort={rest.sort} onOpen={rest.onOpen} onAsk={rest.onAsk} />}
      {node.folders.map((child) => (
        <FolderSection key={child.key} {...rest} node={child} depth={rest.depth + 1} />
      ))}
    </Stack>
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
  const nameField = { type: "string", enum: names.length === 0 ? [""] : names, description: "The catalog: shifts, evidence, gates, edge-cases or receipts." } as const;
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
        description: "List one catalog as the catalogs page shows it for its project: every entry with its key, title, what it is for, its source (shipped, team, person) and whether it is hidden, and every folder.",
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
        description: "Show one catalog on the catalogs page and, with a key, open that entry in the full view.",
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
          "Change a catalog shown on the catalogs page through ns catalog: make a folder, move or rename an entry or a folder, copy the entry in force into the team's or the person's catalog, start a new entry from the template, save an entry's text (checked first), hide or show an entry, or put a shift entry's ready item into a plan (use).",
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


/** The entry open in the full view: its catalog and its key. */
interface Open {
  readonly catalog: string;
  readonly key: string;
}

/**
 * The catalogs of one project, as the catalogs page shows them: the kind the rail picked, as its
 * folders of entry cards, or, while words are searched, every kind's matches together. Search,
 * sources, hidden entries and the order reach every level; an entry opens in the full view; every
 * change is made by `ns catalog`.
 */
export const CatalogBrowser = ({ projectId, catalogs, name, onName }: Readonly<{ projectId: string; catalogs: readonly Catalog[]; name: string; onName: (name: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalog = catalogs.find((candidate) => candidate.name === name);
  const [text, setText] = useState("");
  const [sources, setSources] = useState<CatalogSource[]>([]);
  const [showHidden, setShowHidden] = useState(false);
  const [sort, setSort] = useState<Sort>("name");
  const [foldedKeys, setFolded] = useState<ReadonlySet<string>>(new Set());
  const [open, setOpen] = useState<Open | null>(null);
  const [ask, setAsk] = useState<{ readonly catalog: string; readonly ask: Ask } | null>(null);
  const send = useCatalogChange(projectId, name);
  const filter = useMemo<TreeFilter>(() => ({ text, sources, showHidden }), [text, sources, showHidden]);
  const searching = text.trim() !== "";
  const root = useMemo(() => (catalog === undefined ? null : buildTree(catalog, filter)), [catalog, filter]);
  const everywhere = useMemo(
    () => (searching ? catalogs.map((each) => ({ catalog: each, entries: entriesUnder(buildTree(each, filter)) })).filter((found) => found.entries.length > 0) : []),
    [catalogs, filter, searching],
  );
  const openCatalog = catalogs.find((candidate) => candidate.name === open?.catalog);
  const openEntry = (catalogName: string, key: string) => {
    if (catalogName !== name) onName(catalogName);
    setOpen({ catalog: catalogName, key });
  };
  const show = (next: string) => {
    setOpen(null);
    onName(next);
  };
  useCatalogActions(projectId, catalogs, show, (key) => { setOpen(key === null ? null : { catalog: name, key }); });

  const reading = useMemo<readonly RecordEntry[]>(() => {
    if (openCatalog === undefined || open === null) return [];
    const tree = buildTree(openCatalog, filter);
    const listed = readingList(tree, filter, open.key);
    // An entry outside the list (a broken one, or one the filter no longer shows) still opens, alone.
    const keys = listed.some((entry) => entry.key === open.key) ? listed.map((entry) => ({ key: entry.key, title: entry.title, team: entry.source === CATALOG_SOURCES.team, location: entry.location })) : [{ key: open.key, title: open.key, team: false, location: "" }];
    return keys.map((entry) => ({
      key: entry.key,
      title: entry.title,
      filePath: entry.team ? entry.location : null,
      render: () => <EntryView projectId={projectId} catalog={openCatalog} entryKey={entry.key} onAsk={(made) => { setAsk({ catalog: openCatalog.name, ask: made }); }} />,
    }));
  }, [openCatalog, open, filter, projectId]);

  const toggle = (key: string) => {
    setFolded((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };
  const askCatalog = catalogs.find((candidate) => candidate.name === ask?.catalog);
  const done = (made: Ask, key: string | null) => {
    setAsk(null);
    if (made.kind === "deleteEntry") setOpen(null);
    if ((made.kind === "moveEntry" || made.kind === "copy" || made.kind === "newEntry") && key !== null && askCatalog !== undefined) {
      setFolded((current) => new Set([...current].filter((folded) => !ancestors(key).includes(folded))));
      setOpen({ catalog: askCatalog.name, key });
    }
  };
  const onAsk = (catalogName: string, made: Ask) => { setAsk({ catalog: catalogName, ask: made }); };

  return (
    <Stack gap="md">
      <Paper className={classes.toolbar}>
        <Group gap="sm" wrap="wrap" align="center">
          <TextInput
            aria-label={t("search.everywhere")}
            placeholder={t("search.everywhere")}
            leftSection={<IconSearch size={14} />}
            value={text}
            onChange={(event) => { setText(event.currentTarget.value); }}
            style={{ flex: 1, minWidth: 220 }}
          />
          <Chip.Group multiple value={sources} onChange={(values) => { setSources(Object.values(CATALOG_SOURCES).filter((source) => values.includes(source))); }}>
            <Group gap={6} aria-label={t("filter.sources")} role="group">
              {[CATALOG_SOURCES.shipped, CATALOG_SOURCES.team, CATALOG_SOURCES.person].map((source) => (
                <Chip key={source} value={source} size="sm" variant="outline">
                  {t(`sources.${source}`)}
                </Chip>
              ))}
            </Group>
          </Chip.Group>
          <Select size="sm" w={190} aria-label={t("sort.label")} value={sort} onChange={(value) => { setSort(SORTS.find((each) => each === value) ?? "name"); }} data={SORTS.map((value) => ({ value, label: t(`sort.${value}`) }))} allowDeselect={false} />
          <Switch size="sm" label={t("filter.hidden")} checked={showHidden} onChange={(event) => { setShowHidden(event.currentTarget.checked); }} />
          <Menu position="bottom-end" withinPortal>
            <Menu.Target>
              <Button size="sm" leftSection={<IconPlus size={14} />}>
                {t("add.menu")}
              </Button>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Item onClick={() => { onAsk(name, { kind: "newEntry", inside: "" }); }}>{t("add.entry")}</Menu.Item>
              <Menu.Item onClick={() => { onAsk(name, { kind: "newFolder", inside: "" }); }}>{t("add.folder")}</Menu.Item>
            </Menu.Dropdown>
          </Menu>
        </Group>
      </Paper>
      <Refusal error={send.error} />
      {searching ? (
        <Stack gap="lg" data-testid="catalog-search">
          <Text size="sm" c="dimmed" role="status">
            {t("search.results", { count: everywhere.reduce((sum, found) => sum + found.entries.length, 0) })}
          </Text>
          {everywhere.length === 0 ? (
            <StateView state={{ kind: "empty", message: t("filter.none") }} />
          ) : (
            everywhere.map((found) => (
              <section key={found.catalog.name} className={classes.folder} data-testid="catalog-search-kind" data-catalog={found.catalog.name}>
                <Title order={3} size="h5" className={classes.folderHead}>
                  {isCatalogName(found.catalog.name) ? t(`names.${found.catalog.name}`) : found.catalog.name}
                </Title>
                <CardGrid catalog={found.catalog} entries={found.entries} sort={sort} onOpen={openEntry} onAsk={onAsk} />
              </section>
            ))
          )}
        </Stack>
      ) : (
        catalog !== undefined &&
        root !== null && (
          <Stack gap="lg" data-testid="catalog-tree" data-catalog={catalog.name}>
            <Problems problems={catalog.problems} onOpen={(key) => { setOpen({ catalog: catalog.name, key }); }} />
            {root.entries.length === 0 && root.folders.length === 0 ? (
              <StateView state={{ kind: "empty", message: t("filter.none") }} />
            ) : (
              <FolderBody
                catalog={catalog}
                node={root}
                depth={-1}
                sort={sort}
                folded={(key) => foldedKeys.has(key)}
                onToggle={toggle}
                onOpen={openEntry}
                onAsk={onAsk}
                onHide={(key, scope, hide) => { send.mutate({ action: hide ? CATALOG_ACTIONS.hide : CATALOG_ACTIONS.show, scope, key }); }}
              />
            )}
          </Stack>
        )
      )}
      <RecordReader projectId={projectId} entries={reading} openKey={open?.key ?? null} onOpen={(key) => { setOpen(key === null || openCatalog === undefined ? null : { catalog: openCatalog.name, key }); }} surface={READER_SURFACES.full} />
      {ask !== null && askCatalog !== undefined && <ChangeDialog projectId={projectId} catalog={askCatalog} ask={ask.ask} onClose={() => { setAsk(null); }} onDone={done} />}
    </Stack>
  );
};

/** Every folder above `key`, nearest last. */
const ancestors = (key: string): readonly string[] => {
  const above = parentOf(key);
  return above === "" ? [] : [...ancestors(above), above];
};
