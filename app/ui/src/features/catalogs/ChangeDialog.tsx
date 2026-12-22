import type { Catalog, CatalogChange, CatalogEntry, CatalogGroup, CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES, PROFILE_PICKS, PROFILES_CATALOG } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { isShortName, shortNameOf } from "@core/short-name";
import { Button, Group, Select, Stack, Text, TextInput } from "@mantine/core";
import { useCatalogChange } from "@shared/catalogs/api";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopeOf, scopesFor } from "@shared/catalogs/scopes";
import { ScopeSelect } from "@shared/catalogs/ScopeSelect";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { Dialog } from "@shared/ui/Dialog";
import type { TFunction } from "i18next";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ProjectSelect, useChosenProject } from "./ProjectSelect";
import type { TakenBy } from "./Taken";
import { folderTitle, joinKey, leafOf, parentOf } from "./tree";

/** A change the page asks about before making it. */
export type Ask =
  | { readonly kind: "newFolder"; readonly inside: string }
  | { readonly kind: "newEntry"; readonly inside: string }
  | { readonly kind: "moveEntry"; readonly entry: CatalogEntry; readonly scope: CatalogScope }
  | { readonly kind: "moveFolder"; readonly group: CatalogGroup; readonly scope: CatalogScope }
  | { readonly kind: "copy"; readonly entry: CatalogEntry }
  | { readonly kind: "use"; readonly entry: CatalogEntry }
  | { readonly kind: "deleteEntry"; readonly entry: CatalogEntry }
  | { readonly kind: "deleteFolder"; readonly group: CatalogGroup; readonly scope: CatalogScope };

/** The value the folder picker uses for the catalog's top level, which has no key of its own. */
const TOP = "/";

/** The names a catalog keeps for itself: a folder's own entry, and the file that names the folder. */
const KEPT_NAMES: ReadonlySet<string> = new Set(["general", "readme"]);

/** The questions that put a thing in a folder under a short name, and of those the ones that give it a title or move it. */
const PLACES: ReadonlySet<Ask["kind"]> = new Set(["newFolder", "newEntry", "moveEntry", "moveFolder", "copy"]);
const TITLES: ReadonlySet<Ask["kind"]> = new Set(["newFolder", "newEntry", "copy"]);
const MOVES: ReadonlySet<Ask["kind"]> = new Set(["moveEntry", "moveFolder"]);

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  /** Every catalog the page read, the profiles among them. */
  readonly catalogs: readonly Catalog[];
  readonly ask: Ask;
  readonly onClose: () => void;
  /** Called once the change is made, with the key the thing now has when it has one, and the plan that took its item. */
  readonly onDone: (ask: Ask, key: string | null, taken: TakenBy | null) => void;
}

const subjectKey = (ask: Ask): string => {
  switch (ask.kind) {
    case "newFolder":
    case "newEntry":
      return joinKey(ask.inside, "");
    case "moveFolder":
    case "deleteFolder":
      return ask.group.key;
    default:
      return ask.entry.key;
  }
};

/** The page's translate function, typed to its namespace. */
export type CatalogsT = TFunction<typeof NAMESPACES.catalogs>;

/** What the person filled in the dialog, which the change is made from. */
interface Answers {
  readonly scope: CatalogScope;
  readonly key: string;
  readonly target: string;
  readonly title: string;
  readonly groupDescription: string;
  readonly plan: string;
  readonly shipped: boolean;
}

/** The dialog's title for the change it asks about. */
const titleOf = (t: CatalogsT, ask: Ask, shipped: boolean): string => {
  switch (ask.kind) {
    case "newFolder":
      return t("dialog.newFolder");
    case "newEntry":
      return t("dialog.newEntry");
    case "moveEntry":
      return t("dialog.moveEntry", { title: ask.entry.title });
    case "moveFolder":
      return t("dialog.moveFolder", { title: ask.group.title });
    case "copy":
      return t("dialog.copyEntry", { title: ask.entry.title });
    case "use":
      return t("dialog.useEntry", { title: ask.entry.title });
    case "deleteEntry":
      return t(shipped ? "dialog.deleteShipped" : "dialog.deleteEntry", { title: ask.entry.title });
    case "deleteFolder":
      return t("dialog.deleteFolder", { title: ask.group.title });
  }
};

/** The change the dialog sends for `ask`, from what the person filled in. */
const changeOf = (ask: Ask, { scope, key, target, title, groupDescription, plan, shipped }: Answers): CatalogChange => {
  switch (ask.kind) {
    case "newFolder":
      return { action: CATALOG_ACTIONS.folder, scope, key: target, title: title.trim(), description: groupDescription.trim() };
    case "newEntry":
      return { action: CATALOG_ACTIONS.create, scope, key: target, title: title.trim() };
    case "moveEntry":
      return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target };
    case "moveFolder":
      return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target, folder: true };
    case "copy":
      return { action: CATALOG_ACTIONS.copy, scope, key, to: target, title: title.trim() };
    case "use":
      return { action: CATALOG_ACTIONS.use, scope: CATALOG_SCOPES.team, key, plan: plan.trim() };
    case "deleteEntry":
      // An entry that comes with Nightshift is not the page's to delete: it is hidden for the team.
      return shipped ? { action: CATALOG_ACTIONS.hide, scope: DEFAULT_SCOPE, key } : { action: CATALOG_ACTIONS.remove, scope: scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team, key };
    case "deleteFolder":
      return { action: CATALOG_ACTIONS.remove, scope: ask.scope, key, folder: true };
  }
};

/** The folders a thing can go into: the top level, then every folder but the moved folder and those inside it. */
const foldersFor = (t: CatalogsT, catalog: Catalog, ask: Ask, key: string): { value: string; label: string }[] => [
  { value: TOP, label: t("topLevel") },
  ...catalog.groups.filter((group) => ask.kind !== "moveFolder" || !(group.key === key || group.key.startsWith(`${key}/`))).map((group) => ({ value: group.key, label: folderTitle(catalog, group.key) })),
];

/** The confirm button's words: what it does. An entry that comes with Nightshift is hidden, not deleted. */
const confirmLabelOf = (t: CatalogsT, ask: Ask, shipped: boolean): string => (shipped ? t("dialog.hideInstead") : t(`dialog.confirm.${ask.kind}`));

/** The titles of the profiles that name what `ask` takes from its place, when nothing answers there afterwards. */
const profilesLeftWithout = (catalogs: readonly Catalog[], catalog: Catalog, ask: Ask, shipped: boolean): readonly string[] => {
  const pick = PROFILE_PICKS.find((each) => each.catalog === catalog.name);
  const leaves = ask.kind === "moveFolder" || ((ask.kind === "moveEntry" || (ask.kind === "deleteEntry" && !shipped)) && ask.entry.replaced.length === 0);
  if (pick === undefined || !leaves) return [];
  const key = subjectKey(ask);
  const isTaken = (named: string) => named === key || (ask.kind === "moveFolder" && named.startsWith(`${key}/`));
  const profiles = catalogs.find((each) => each.name === PROFILES_CATALOG)?.entries ?? [];
  return profiles.filter((profile) => profile.facts.some((fact) => fact.name === pick.fact && isTaken(fact.value))).map((profile) => profile.title);
};

/** Whether the catalog `scope` writes to holds an entry, or for a folder a folder, at `key` already. */
const isTaken = (catalog: Catalog, scope: CatalogScope, key: string, folder: boolean): boolean => {
  const isIn = (sources: readonly CatalogSource[]) => sources.some((source) => scopeOf(source) === scope);
  return folder ? catalog.groups.some((group) => group.key === key && isIn(group.heldBy)) : catalog.entries.some((entry) => entry.key === key && isIn([entry.source, ...entry.replaced]));
};

/** How many entries the folder to delete still holds in the catalog it is deleted from. */
const heldIn = (catalog: Catalog, ask: Ask): number =>
  ask.kind === "deleteFolder"
    ? catalog.entries.filter((entry) => entry.key.startsWith(`${ask.group.key}/`) && [entry.source, ...entry.replaced].some((source) => scopeOf(source) === ask.scope)).length
    : 0;

/** What the person filled in to place a thing: its short name, with whether that name can stand, its title, and what a folder to delete still holds. */
interface Placed {
  readonly short: string;
  readonly isRefused: boolean;
  readonly title: string;
  readonly held: number;
}

/** Whether a change that puts nothing in a plan has all it needs. */
const isComplete = (ask: Ask, { short, isRefused, title, held }: Placed): boolean => {
  const isPlaced = !PLACES.has(ask.kind) || (short !== "" && !isRefused);
  const isTitled = !TITLES.has(ask.kind) || title.trim() !== "";
  return isPlaced && isTitled && held === 0;
};

/** One question before a change: where a new or moved thing goes, which plan takes an item, or whether to delete. */
export const ChangeDialog = ({ place, catalog, catalogs, ask, onClose, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  // An item goes into a project's plan: the page's project, or, on the catalogs every project reads, the one chosen in the dialog.
  const chosen = useChosenProject(place);
  const planProject = chosen.projectId;
  const send = useCatalogChange(ask.kind === "use" ? planProject : place, catalog.name);
  const key = subjectKey(ask);
  const creating = ask.kind === "newFolder" || ask.kind === "newEntry";
  const [inside, setInside] = useState(creating ? ask.inside : parentOf(key));
  const [name, setName] = useState(creating ? "" : leafOf(key));
  const scopes = scopesFor(place);
  const [scope, setScope] = useState<CatalogScope>("scope" in ask ? ask.scope : DEFAULT_SCOPE);
  const [title, setTitle] = useState(ask.kind === "copy" ? ask.entry.title : "");
  /** The short name follows the title until the person writes one. */
  const [named, setNamed] = useState(false);
  const [groupDescription, setGroupDescription] = useState("");
  const [plan, setPlan] = useState("");
  const shipped = ask.kind === "deleteEntry" && scopeOf(ask.entry.source) === null;
  const short = name.trim();
  const target = joinKey(inside, short);
  const leftWithout = profilesLeftWithout(catalogs, catalog, ask, shipped);

  const placed = PLACES.has(ask.kind);
  const titled = TITLES.has(ask.kind);
  /** Whether a move names the place the thing is at already. */
  const unmoved = MOVES.has(ask.kind) && target === key;
  const nameProblem = (): string | undefined => {
    if (!placed || unmoved) return undefined;
    if (short === "") return titled && title.trim() === "" ? undefined : t("dialog.nameNeeded");
    if (!isShortName(short) || KEPT_NAMES.has(short)) return t("dialog.nameWrong");
    return isTaken(catalog, scope, target, ask.kind === "newFolder" || ask.kind === "moveFolder") ? t("refused.taken") : undefined;
  };
  const nameWrong = nameProblem();
  const held = heldIn(catalog, ask);
  const canConfirm = ask.kind === "use" ? plan.trim() !== "" && planProject !== null : isComplete(ask, { short, isRefused: nameWrong !== undefined || unmoved, title, held });
  const confirm = () => {
    const taken = ask.kind === "use" && planProject !== null ? { entry: key, projectId: planProject, plan: plan.trim() } : null;
    send.mutate(changeOf(ask, { scope, key, target, title, groupDescription, plan, shipped }), { onSuccess: () => { onDone(ask, placed ? target : null, taken); } });
  };
  const destructive = ask.kind === "deleteEntry" || ask.kind === "deleteFolder";
  const folders = foldersFor(t, catalog, ask, key);

  return (
    <Dialog opened onClose={onClose} title={titleOf(t, ask, shipped)} centered data-testid="catalog-dialog">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (canConfirm) confirm();
        }}
      >
        <Stack gap="sm">
          {titled && (
            <TextInput
              label={t("dialog.title")}
              value={title}
              onChange={(event) => {
                setTitle(event.currentTarget.value);
                if (!named) setName(shortNameOf(event.currentTarget.value));
              }}
              required
              dir="auto"
              data-autofocus
            />
          )}
          {ask.kind === "newFolder" && <TextInput label={t("dialog.groupDescription")} value={groupDescription} onChange={(event) => { setGroupDescription(event.currentTarget.value); }} dir="auto" />}
          {titled && <ScopeSelect label={t("dialog.where")} scopes={scopes} value={scope} onChange={setScope} />}
          {placed && (
            <>
              <Select label={t("dialog.folderKey")} value={inside === "" ? TOP : inside} onChange={(value) => { setInside(value === null || value === TOP ? "" : value); }} data={folders} allowDeselect={false} searchable />
              <TextInput
                label={t("dialog.name")}
                description={t("dialog.nameHelp")}
                value={name}
                onChange={(event) => {
                  setName(event.currentTarget.value);
                  setNamed(true);
                }}
                required
                error={nameWrong}
                dir="ltr"
                {...(titled ? {} : { "data-autofocus": true })}
              />
              {unmoved && (
                <Text size="sm" c="dimmed">
                  {t("dialog.unmoved")}
                </Text>
              )}
            </>
          )}
          {ask.kind === "use" && place === null && <ProjectSelect label={t("dialog.project")} chosen={chosen} onChange={() => { setPlan(""); }} />}
          {ask.kind === "use" && planProject !== null && <PlanPicker key={planProject} projectId={planProject} label={t("dialog.plan")} value={plan} onChange={setPlan} />}
          {ask.kind === "deleteEntry" && <Text size="sm">{shipped ? t("dialog.deleteShippedBody") : t("dialog.deleteEntryBody", { scope: t(`scopes.${scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team}`) })}</Text>}
          {ask.kind === "deleteFolder" && <Text size="sm">{held === 0 ? t("dialog.deleteFolderBody") : t("dialog.folderHolds", { count: held })}</Text>}
          {leftWithout.length > 0 && <Text size="sm">{t("dialog.namedBy", { profiles: leftWithout.join(", ") })}</Text>}
          <Refusal error={send.error} />
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onClose} disabled={send.isPending}>
              {t("dialog.cancel")}
            </Button>
            <Button type="submit" {...(destructive && !shipped ? { color: "red" } : {})} disabled={!canConfirm} loading={send.isPending}>
              {confirmLabelOf(t, ask, shipped)}
            </Button>
          </Group>
        </Stack>
      </form>
    </Dialog>
  );
};
