import type { Catalog, CatalogEntry, CatalogSource } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SOURCES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Button, Chip, Group, Menu, Paper, Select, Stack, Switch, Text, TextInput, Title } from "@mantine/core";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { StateView } from "@shared/ui/StateView";
import { IconPlus, IconSearch } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogChange } from "./api";
import classes from "./catalogs.module.css";
import type { Ask } from "./ChangeDialog";
import { ChangeDialog } from "./ChangeDialog";
import { EntryCarousel } from "./EntryCarousel";
import { EntryView } from "./EntryView";
import { Refusal } from "./Refusal";
import type { CatalogPlace, TreeFilter } from "./tree";
import { buildTree, entriesUnder, parentOf, scopesFor } from "./tree";
import { useCatalogTitle } from "./words";
import { useCatalogActions } from "./use-catalog-actions";
import { CardGrid, FolderBody, Problems, type Sort, SORTS } from "./CatalogTree";

/** The sources the filter offers, in the order it lists them; a folder a project's rules add shows as its own badge, not here. */
const FILTER_SOURCES = [CATALOG_SOURCES.shipped, CATALOG_SOURCES.team, CATALOG_SOURCES.person] as const;

/** The filter's sources that some entry of `catalogs` comes from. */
const sourcesIn = (catalogs: readonly Catalog[]): CatalogSource[] => {
  const held = new Set(catalogs.flatMap((catalog) => catalog.entries.map((entry) => entry.source)));
  return FILTER_SOURCES.filter((source) => held.has(source));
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
export const CatalogBrowser = ({ place, catalogs, name, onName }: Readonly<{ place: CatalogPlace; catalogs: readonly Catalog[]; name: string; onName: (name: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const titleOf = useCatalogTitle();
  const catalog = catalogs.find((candidate) => candidate.name === name);
  const [text, setText] = useState("");
  const [sources, setSources] = useState<CatalogSource[]>([]);
  const [showHidden, setShowHidden] = useState(false);
  const [sort, setSort] = useState<Sort>("name");
  const [foldedKeys, setFoldedKeys] = useState<ReadonlySet<string>>(new Set());
  const [open, setOpen] = useState<Open | null>(null);
  const [ask, setAsk] = useState<{ readonly catalog: string; readonly ask: Ask } | null>(null);
  const send = useCatalogChange(place, name);
  const scopes = scopesFor(place);
  const present = useMemo(() => sourcesIn(catalogs), [catalogs]);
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
  useCatalogActions(place, catalogs, show, (key) => { setOpen(key === null ? null : { catalog: name, key }); });

  // Every entry the page shows of the open one's catalog, in the page's order: the carousel steps through them all.
  const listed = useMemo<readonly CatalogEntry[]>(() => {
    if (openCatalog === undefined || open === null) return [];
    // The open entry is nearly always in the catalog on screen, whose tree is already built.
    return entriesUnder(openCatalog === catalog && root !== null ? root : buildTree(openCatalog, filter));
  }, [openCatalog, open, catalog, root, filter]);
  const inList = open !== null && listed.some((entry) => entry.key === open.key);
  // An entry outside the list (a broken one, or one the filter no longer shows) still opens, alone, as a record.
  const reading = useMemo<readonly RecordEntry[]>(() => {
    if (openCatalog === undefined || open === null || inList) return [];
    return [{ key: open.key, title: open.key, filePath: null, render: () => <EntryView place={place} catalog={openCatalog} entryKey={open.key} onAsk={(made) => { setAsk({ catalog: openCatalog.name, ask: made }); }} /> }];
  }, [openCatalog, open, inList, place]);
  const openInCatalog = (key: string | null) => { setOpen(key === null || openCatalog === undefined ? null : { catalog: openCatalog.name, key }); };

  const toggle = (key: string) => {
    setFoldedKeys((current) => {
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
      setFoldedKeys((current) => new Set([...current].filter((folded) => !ancestors(key).includes(folded))));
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
          {/* A source is offered only when the catalogs hold entries from it, and only when there is a choice. */}
          {present.length > 1 && (
            <Chip.Group multiple value={sources} onChange={(values) => { setSources(FILTER_SOURCES.filter((source) => values.includes(source))); }}>
              <Group gap={6} aria-label={t("filter.sources")} role="group">
                {present.map((source) => (
                  <Chip key={source} value={source} size="sm" variant="outline">
                    {t(`sources.${source}`)}
                  </Chip>
                ))}
              </Group>
            </Chip.Group>
          )}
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
                  {titleOf(found.catalog.name)}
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
                scopes={scopes}
              />
            )}
          </Stack>
        )
      )}
      <EntryCarousel
        place={place}
        catalog={inList ? openCatalog : undefined}
        entries={listed}
        openKey={open?.key ?? null}
        onOpen={openInCatalog}
        onAsk={(made) => { if (openCatalog !== undefined) setAsk({ catalog: openCatalog.name, ask: made }); }}
      />
      <RecordReader projectId={place} entries={reading} openKey={inList ? null : (open?.key ?? null)} onOpen={openInCatalog} surface={READER_SURFACES.full} />
      {ask !== null && askCatalog !== undefined && <ChangeDialog place={place} catalog={askCatalog} ask={ask.ask} onClose={() => { setAsk(null); }} onDone={done} />}
    </Stack>
  );
};

/** Every folder above `key`, nearest last. */
const ancestors = (key: string): readonly string[] => {
  const above = parentOf(key);
  return above === "" ? [] : [...ancestors(above), above];
};
