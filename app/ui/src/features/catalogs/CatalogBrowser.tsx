import { type Catalog, type CatalogEntry, CATALOG_ACTIONS, PROFILES_CATALOG } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Menu, Stack } from "@mantine/core";
import { useCatalogChange } from "@shared/catalogs/api";
import type { EntryDraft } from "@shared/catalogs/EntryForm";
import { Problems } from "@shared/catalogs/Problems";
import { profilePath } from "@shared/catalogs/profile-path";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopesFor } from "@shared/catalogs/scopes";
import { useCatalogActions } from "@shared/catalogs/use-catalog-actions";
import { YourFolders } from "@shared/catalogs/YourFolders";
import { type RecordEntry, RecordReader, READER_SURFACES } from "@shared/records/RecordReader";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { AddButton, InPageBar } from "@shared/ui/PageActions";
import { StateView, type ViewState } from "@shared/ui/StateView";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import type { Ask } from "./change";
import { ChangeDialog } from "./ChangeDialog";
import { EntryView } from "./EntryView";
import { Taken, type TakenBy } from "./Taken";
import { type TreeFilter, buildTree, entriesUnder, parentOf } from "./tree";
import { FolderBody, type MoveEntry, type Sort, SORTS } from "./CatalogTree";
import { ProjectSelect, useChosenProject } from "@shared/catalogs/ProjectSelect";
import { CatalogTools } from "./CatalogTools";
import { SearchResults } from "./SearchResults";

const NO_FILTER: TreeFilter = { text: "", sources: [], showHidden: false };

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
export const CatalogBrowser = ({ place, catalogs, name, onName, onPlace }: Readonly<{ place: CatalogPlace; catalogs: readonly Catalog[]; name: string; onName: (name: string) => void; /** Shows the catalogs of another place. */ onPlace: (place: CatalogPlace) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalog = catalogs.find((candidate) => candidate.name === name);
  const [filter, setFilter] = useState<TreeFilter>(NO_FILTER);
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
  const searching = filter.text.trim() !== "";
  const root = useMemo(() => (catalog === undefined ? null : buildTree(catalog, filter)), [catalog, filter]);
  const openCatalog = catalogs.find((candidate) => candidate.name === open?.catalog);
  /** Opens an entry, or none, and lets go of what was typed in the one before. */
  const openNow = (next: Open | null) => {
    typed.current = null;
    setOpen(next);
  };
  /** Where a change was saved, shown once its form is gone: a move while the form still holds its words would ask to lose them. */
  const [savedAt, setSavedAt] = useState<{ readonly place: CatalogPlace } | null>(null);
  useEffect(() => {
    if (savedAt === null) return;
    setSavedAt(null);
    onPlace(savedAt.place);
  }, [savedAt, onPlace]);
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
          onPlace={(at) => { setSavedAt({ place: at }); }}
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
  const done = (made: Ask, key: string | null, by: TakenBy | null, at: CatalogPlace) => {
    setAsk(null);
    if (made.kind !== "use" && at !== place) setSavedAt({ place: at });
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
    if (filter.sources.length === 0 && !filter.showHidden) return { kind: "empty", message: t("filter.allHidden"), action: { label: t("filter.hidden"), onClick: () => { setFilter({ ...filter, showHidden: true }); } } };
    return { kind: "empty", message: t("filter.none") };
  };

  return (
    <Stack gap="md">
      <CatalogTools catalogs={catalogs} listed={searching ? catalogs : catalogs.filter((each) => each === catalog)} filter={filter} onFilter={setFilter} sorts={sorts} sort={sort} onSort={setChosenSort} />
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
        <SearchResults catalogs={catalogs} filter={filter} sort={sort} onOpen={show} onAsk={onAsk} />
      ) : (
        catalog !== undefined &&
        root !== null && (
          <Stack gap="lg" data-testid="catalog-tree" data-catalog={catalog.name}>
            <YourFolders catalog={catalog.name} projectId={place ?? chosen.projectId} project={place === null && <ProjectSelect label={t("dialog.project")} chosen={chosen} />} />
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
