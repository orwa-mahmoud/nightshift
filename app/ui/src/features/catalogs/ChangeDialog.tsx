import { type Catalog, CATALOG_SCOPES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { isShortName, shortNameOf } from "@core/short-name";
import { Button, Select, Stack, Text, TextInput } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useCatalogChange } from "@shared/catalogs/api";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, DEFAULT_SCOPE, scopeOf } from "@shared/catalogs/scopes";
import { KeepFor } from "@shared/catalogs/KeepFor";
import { useKeeping } from "@shared/catalogs/use-keeping";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ProjectSelect, useChosenProject } from "@shared/catalogs/ProjectSelect";
import type { TakenBy } from "./Taken";
import { joinKey, leafOf, parentOf } from "./tree";
import { type Ask, TOP, KEPT_NAMES, subjectKey, titleOf, changeOf, foldersFor, confirmLabelOf, givesBack, profilesLeftWithout, isTaken, heldIn, isComplete, PLACES, TITLES, MOVES } from "./change";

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

/** One question before a change: where a new or moved thing goes, which plan takes an item, or whether to delete. */
export const ChangeDialog = ({ place, catalog, catalogs, ask, onClose, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const format = useFormat();
  // An item goes into a project's plan: the page's project, or, on the catalogs every project reads, the one chosen in the dialog.
  const chosen = useChosenProject(place);
  const planProject = chosen.projectId;
  const keeping = useKeeping(place, "scope" in ask ? ask.scope : DEFAULT_SCOPE);
  const { scope } = keeping;
  const send = useCatalogChange(ask.kind === "use" ? planProject : place, catalog.name);
  const key = subjectKey(ask);
  const creating = ask.kind === "newFolder" || ask.kind === "newEntry";
  const [inside, setInside] = useState(creating ? ask.inside : parentOf(key));
  const [name, setName] = useState(creating ? "" : leafOf(key));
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
  /** What becomes of the entry the person asked to delete. */
  const deletionSays = (): string => {
    if (ask.kind !== "deleteEntry" || shipped) return t("dialog.deleteShippedBody");
    if (givesBack(ask)) return t("dialog.giveBackBody");
    return t("dialog.deleteEntryBody", { scope: t(`scopes.${scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team}`) });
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
          {titled && <KeepFor keeping={keeping} />}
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
          {ask.kind === "deleteEntry" && <Text size="sm">{deletionSays()}</Text>}
          {ask.kind === "deleteFolder" && <Text size="sm">{held === 0 ? t("dialog.deleteFolderBody") : t("dialog.folderHolds", { count: held })}</Text>}
          {leftWithout.length > 0 && <Text size="sm">{t("dialog.namedBy", { profiles: format.names(leftWithout) })}</Text>}
          <DialogFooter note={<Refusal error={send.error} />}>
            <Button variant="default" onClick={onClose} disabled={send.isPending}>
              {t("dialog.cancel")}
            </Button>
            <Button type="submit" {...(destructive && !shipped ? { color: "red" } : {})} disabled={!canConfirm} loading={send.isPending}>
              {confirmLabelOf(t, ask, shipped)}
            </Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};
