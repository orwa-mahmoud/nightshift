import type { Catalog, CatalogEntry, CatalogSource } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SOURCES, PROFILES_CATALOG } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Chip, Group, Menu, Stack, Switch, Text, Title } from "@mantine/core";
import { useCatalogChange } from "@shared/catalogs/api";
import type { EntryDraft } from "@shared/catalogs/EntryForm";
import { Problems } from "@shared/catalogs/Problems";
import { profilePath } from "@shared/catalogs/profile-path";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopesFor } from "@shared/catalogs/scopes";
import { useCatalogActions } from "@shared/catalogs/use-catalog-actions";
import { isCatalogName, useCatalogTitle } from "@shared/catalogs/words";
import { YourFolders } from "@shared/catalogs/YourFolders";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader, READER_SURFACES } from "@shared/records/RecordReader";
import { FilterPopover, SearchField, ShapeTools, SortMenu } from "@shared/table/TableTools";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { AddButton, InPageBar } from "@shared/ui/PageActions";
import { StateView, type ViewState } from "@shared/ui/StateView";
import { useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import classes from "./catalogs.module.css";
import type { Ask } from "./ChangeDialog";
import { ChangeDialog } from "./ChangeDialog";
import { EntryView } from "./EntryView";
import { Taken, type TakenBy } from "./Taken";
import type { TreeFilter } from "./tree";
import { buildTree, entriesUnder, parentOf } from "./tree";
import { CardGrid, FolderBody, type MoveEntry, type Sort, SORTS } from "./CatalogTree";
import { ProjectSelect, useChosenProject } from "./ProjectSelect";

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
  /** Just made from the template or copied, so it opens ready to be written. */
  readonly fresh?: boolean;
}

/**
 * The catalogs of one project, as the catalogs page shows them: the kind the rail picked, as its
 * folders of entry cards, or, while words are searched, every kind's matches together, the profiles
 * in Settings among them. Search, sources, hidden entries and the order reach every level; an entry opens in the full view; every
 * change is made by `ns catalog`.
 */
export const CatalogBrowser = ({ place, catalogs, name, onName }: Readonly<{ place: CatalogPlace; catalogs: readonly Catalog[]; name: string; onName: (name: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const titleOf = useCatalogTitle();
  const catalog = catalogs.find((candidate) => candidate.name === name);
  const [text, setText] = useState("");
  const [sources, setSources] = useState<CatalogSource[]>([]);
  const [showHidden, setShowHidden] = useState(false);
  const [chosenSort, setChosenSort] = useState<Sort | null>(null);
  // A catalog a person puts in order opens in that order; any other by name.
  const sorts = SORTS.filter((each) => each !== "order" || catalog?.ordered === true);
  const sort: Sort = chosenSort !== null && sorts.includes(chosenSort) ? chosenSort : (sorts[0] ?? "name");
  const [foldedKeys, setFoldedKeys] = useState<ReadonlySet<string>>(new Set());
  const [open, setOpen] = useState<Open | null>(null);
  const [ask, setAsk] = useState<{ readonly catalog: string; readonly ask: Ask } | null>(null);
  /** The plan that just took an entry's item, until the person closes the line that says so. */
  const [taken, setTaken] = useState<TakenBy | null>(null);
  /** What is typed into the open entry's form and not saved; the reader draws the entry anew when it fills the screen. */
  const typed = useRef<{ readonly key: string; readonly draft: EntryDraft } | null>(null);
  /** The move that waits for the person's word, since it would lose what is typed. */
  const [leaving, setLeaving] = useState<{ readonly go: () => void } | null>(null);
  /** The project whose own folders are shown. */
  const chosen = useChosenProject(place);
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
  /** Opens an entry, or none, and lets go of what was typed in the one before. */
  const openNow = (next: Open | null) => {
    typed.current = null;
    setOpen(next);
  };
  const navigate = useNavigate();
  /** Makes a move that closes the open entry, once the person lets go of what is typed there; false while they are asked. */
  const leave = (go: () => void): boolean => {
    if (typed.current === null) go();
    else setLeaving({ go });
    return typed.current === null;
  };
  /** Shows a kind, or one of its entries, and says whether it is shown. The profiles live in Settings, so that is where one opens. */
  const show = (catalogName: string, key: string | null): boolean => {
    if (catalogName === PROFILES_CATALOG) {
      void navigate(profilePath(key));
      return true;
    }
    if (key !== null && open?.catalog === catalogName && open.key === key) return true;
    return leave(() => {
      onName(catalogName);
      openNow(key === null ? null : { catalog: catalogName, key });
    });
  };
  useCatalogActions(place, catalogs, show);

  // Every entry the page shows of the open one's catalog, in the page's order: the reader steps through them all.
  const listed = useMemo<readonly CatalogEntry[]>(() => {
    if (openCatalog === undefined || open === null) return [];
    // The open entry is nearly always in the catalog on screen, whose tree is already built.
    return entriesUnder(openCatalog === catalog && root !== null ? root : buildTree(openCatalog, filter));
  }, [openCatalog, open, catalog, root, filter]);
  const askHere = useCallback((made: Ask) => { if (openCatalog !== undefined) setAsk({ catalog: openCatalog.name, ask: made }); }, [openCatalog]);
  const inList = open !== null && listed.some((entry) => entry.key === open.key);
  const record = useCallback(
    (from: Catalog, key: string, title: string): RecordEntry => ({
      key,
      title,
      filePath: null,
      render: () => (
        <EntryView
          place={place}
          catalog={from}
          entryKey={key}
          fresh={open?.fresh === true && open.key === key}
          onAsk={askHere}
          notice={taken?.entry === key && <Taken by={taken} onClose={() => { setTaken(null); }} />}
          kept={typed.current?.key === key ? typed.current.draft : null}
          onTyped={(draft) => { typed.current = draft === null ? null : { key, draft }; }}
        />
      ),
    }),
    [place, open, askHere, taken],
  );
  const reading = useMemo<readonly RecordEntry[]>(() => {
    if (openCatalog === undefined || open === null) return [];
    // An entry outside the list (a broken one, or one the filter no longer shows) still opens, alone.
    if (inList) return listed.map((entry) => record(openCatalog, entry.key, entry.title));
    return [record(openCatalog, open.key, openCatalog.entries.find((entry) => entry.key === open.key)?.title ?? open.key)];
  }, [openCatalog, open, inList, listed, record]);
  const goTo = (key: string | null) => { openNow(key === null || openCatalog === undefined ? null : { catalog: openCatalog.name, key }); };
  const openInCatalog = (key: string | null) => { leave(() => { goTo(key); }); };

  const toggle = (key: string) => {
    setFoldedKeys((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };
  const askCatalog = catalogs.find((candidate) => candidate.name === ask?.catalog);
  const done = (made: Ask, key: string | null, by: TakenBy | null) => {
    setAsk(null);
    setTaken(by);
    if (made.kind === "deleteEntry") openNow(null);
    if ((made.kind === "moveEntry" || made.kind === "copy" || made.kind === "newEntry") && key !== null && askCatalog !== undefined) {
      setFoldedKeys((current) => new Set([...current].filter((folded) => !ancestors(key).includes(folded))));
      openNow({ catalog: askCatalog.name, key, fresh: made.kind !== "moveEntry" });
    }
  };
  const moveEntry: MoveEntry = (key, past) => {
    // One move at a time: each is made from the order the one before it left.
    if (send.isPending) return;
    // The whole order is written, entries the filter leaves out included, so none loses its place.
    const keys = (catalog?.entries ?? []).map((entry) => entry.key);
    const [from, to] = [keys.indexOf(key), keys.indexOf(past)];
    if (from < 0 || to < 0) return;
    keys.splice(from, 1);
    keys.splice(to, 0, key);
    send.mutate({ action: CATALOG_ACTIONS.order, scope: DEFAULT_SCOPE, keys });
  };
  const onAsk = (catalogName: string, made: Ask) => { setAsk({ catalog: catalogName, ask: made }); };
  /** Why a catalog shows nothing: it holds nothing, everything in it is hidden, or nothing passes the filter. */
  const nothingShown = (of: Catalog): ViewState => {
    if (of.entries.length === 0 && of.groups.length === 0) return { kind: "empty", message: t("filter.nothingYet"), action: { label: t("add.entry"), onClick: () => { onAsk(of.name, { kind: "newEntry", inside: "" }); } } };
    if (sources.length === 0 && !showHidden) return { kind: "empty", message: t("filter.allHidden"), action: { label: t("filter.hidden"), onClick: () => { setShowHidden(true); } } };
    return { kind: "empty", message: t("filter.none") };
  };

  return (
    <Stack gap="md">
      <InPageBar slot="tools">
        <ShapeTools>
          <SortMenu options={sorts.map((value) => ({ value, label: t(`sort.${value}`) }))} value={sort} onChange={(value) => { setChosenSort(SORTS.find((each) => each === value) ?? "name"); }} />
          <FilterPopover active={sources.length > 0 || showHidden}>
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
            <Switch size="sm" label={t("filter.hidden")} checked={showHidden} onChange={(event) => { setShowHidden(event.currentTarget.checked); }} />
          </FilterPopover>
        </ShapeTools>
      </InPageBar>
      <InPageBar slot="search">
        <SearchField label={t("search.everywhere")} value={text} onChange={setText} />
      </InPageBar>
      <InPageBar slot="primary">
        <Menu position="bottom-end" withinPortal>
          <Menu.Target>
            <AddButton label={t("add.menu")} />
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item onClick={() => { onAsk(name, { kind: "newEntry", inside: "" }); }}>{t("add.entry")}</Menu.Item>
            <Menu.Item onClick={() => { onAsk(name, { kind: "newFolder", inside: "" }); }}>{t("add.folder")}</Menu.Item>
          </Menu.Dropdown>
        </Menu>
      </InPageBar>
      <Refusal error={send.error} />
      {taken !== null && open === null && <Taken by={taken} onClose={() => { setTaken(null); }} />}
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
                <CardGrid catalog={found.catalog} entries={found.entries} sort={sort} onOpen={show} onAsk={onAsk} />
              </section>
            ))
          )}
        </Stack>
      ) : (
        catalog !== undefined &&
        root !== null && (
          <Stack gap="lg" data-testid="catalog-tree" data-catalog={catalog.name}>
            {isCatalogName(catalog.name) && <Text size="sm">{t(`about.${catalog.name}`)}</Text>}
            <YourFolders catalog={catalog.name} projectId={chosen.projectId} project={<ProjectSelect label={t("dialog.project")} chosen={chosen} />} />
            <Problems problems={catalog.problems} onOpen={(key) => { openNow({ catalog: catalog.name, key }); }} />
            {root.entries.length === 0 && root.folders.length === 0 ? (
              <StateView state={nothingShown(catalog)} />
            ) : (
              <FolderBody
                catalog={catalog}
                node={root}
                depth={-1}
                sort={sort}
                folded={(key) => foldedKeys.has(key)}
                onToggle={toggle}
                onOpen={show}
                onAsk={onAsk}
                onHide={(key, scope, hide) => { send.mutate({ action: hide ? CATALOG_ACTIONS.hide : CATALOG_ACTIONS.show, scope, key }); }}
                onMove={catalog.ordered && sort === "order" ? moveEntry : undefined}
                scopes={scopes}
              />
            )}
          </Stack>
        )
      )}
      <RecordReader projectId={place} entries={reading} openKey={open?.key ?? null} onOpen={openInCatalog} surface={READER_SURFACES.dialog} />
      {ask !== null && askCatalog !== undefined && <ChangeDialog place={place} catalog={askCatalog} catalogs={catalogs} ask={ask.ask} onClose={() => { setAsk(null); }} onDone={done} />}
      {leaving !== null && (
        <ConfirmDialog
          opened
          title={t("leave.title")}
          body={t("leave.body", { title: openCatalog?.entries.find((entry) => entry.key === open?.key)?.title ?? open?.key ?? "" })}
          action={t("leave.go")}
          onClose={() => { setLeaving(null); }}
          onConfirm={leaving.go}
        />
      )}
    </Stack>
  );
};

/** Every folder above `key`, nearest last. */
const ancestors = (key: string): readonly string[] => {
  const above = parentOf(key);
  return above === "" ? [] : [...ancestors(above), above];
};
