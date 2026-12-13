import type { Catalog, CatalogChange, CatalogEntry, CatalogGroup, CatalogScope } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Modal, Select, Stack, Text, TextInput } from "@mantine/core";
import { usePlans } from "@shared/plans/use-plans";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogChange } from "./api";
import { Refusal } from "./Refusal";
import { joinKey, leafOf, parentOf, scopeOf } from "./tree";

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

interface Props {
  readonly projectId: string;
  readonly catalog: Catalog;
  readonly ask: Ask;
  readonly onClose: () => void;
  /** Called once the change is made, with the key the thing now has when it has one. */
  readonly onDone: (ask: Ask, key: string | null) => void;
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

/** One question before a change: where a new or moved thing goes, which plan takes an item, or whether to delete. */
export const ChangeDialog = ({ projectId, catalog, ask, onClose, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const send = useCatalogChange(projectId, catalog.name);
  const plans = usePlans(projectId, ask.kind === "use");
  const key = subjectKey(ask);
  const creating = ask.kind === "newFolder" || ask.kind === "newEntry";
  const [inside, setInside] = useState(creating ? ask.inside : parentOf(key));
  const [name, setName] = useState(creating ? "" : leafOf(key));
  const [scope, setScope] = useState<CatalogScope>("scope" in ask ? ask.scope : CATALOG_SCOPES.team);
  const [groupTitle, setGroupTitle] = useState("");
  const [groupDescription, setGroupDescription] = useState("");
  const [plan, setPlan] = useState("");
  const shipped = ask.kind === "deleteEntry" && scopeOf(ask.entry.source) === null;
  const target = joinKey(inside, name.trim());

  const titles: Readonly<Record<Ask["kind"], string>> = {
    newFolder: t("dialog.newFolder"),
    newEntry: t("dialog.newEntry"),
    moveEntry: t("dialog.moveEntry", { title: "entry" in ask ? ask.entry.title : "" }),
    moveFolder: t("dialog.moveFolder", { title: "group" in ask ? ask.group.title : "" }),
    copy: t("dialog.copyEntry", { title: "entry" in ask ? ask.entry.title : "" }),
    use: t("dialog.useEntry", { title: "entry" in ask ? ask.entry.title : "" }),
    deleteEntry: t(shipped ? "dialog.deleteShipped" : "dialog.deleteEntry", { title: "entry" in ask ? ask.entry.title : "" }),
    deleteFolder: t("dialog.deleteFolder", { title: "group" in ask ? ask.group.title : "" }),
  };

  const change = (): CatalogChange => {
    switch (ask.kind) {
      case "newFolder":
        return { action: CATALOG_ACTIONS.folder, scope, key: target, ...(groupTitle.trim() === "" ? {} : { title: groupTitle.trim(), description: groupDescription.trim() }) };
      case "newEntry":
        return { action: CATALOG_ACTIONS.create, scope, key: target };
      case "moveEntry":
        return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target };
      case "moveFolder":
        return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target, folder: true };
      case "copy":
        return { action: CATALOG_ACTIONS.copy, scope, key, to: target };
      case "use":
        return { action: CATALOG_ACTIONS.use, scope: CATALOG_SCOPES.team, key, plan: plan.trim() };
      case "deleteEntry":
        // An entry that comes with Nightshift is not the page's to delete: it is hidden for the team.
        return shipped ? { action: CATALOG_ACTIONS.hide, scope: CATALOG_SCOPES.team, key } : { action: CATALOG_ACTIONS.remove, scope: scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team, key };
      case "deleteFolder":
        return { action: CATALOG_ACTIONS.remove, scope: ask.scope, key, folder: true };
    }
  };
  const placed = ask.kind === "newFolder" || ask.kind === "newEntry" || ask.kind === "moveEntry" || ask.kind === "moveFolder" || ask.kind === "copy";
  const chooseScope = ask.kind === "newFolder" || ask.kind === "newEntry" || ask.kind === "copy";
  const ready = ask.kind === "use" ? plan.trim() !== "" : !placed || name.trim() !== "";
  const confirm = () => {
    send.mutate(change(), { onSuccess: () => { onDone(ask, placed ? target : null); } });
  };
  const destructive = ask.kind === "deleteEntry" || ask.kind === "deleteFolder";
  const folders = [{ value: TOP, label: t("topLevel") }, ...catalog.groups.filter((group) => ask.kind !== "moveFolder" || !(group.key === key || group.key.startsWith(`${key}/`))).map((group) => ({ value: group.key, label: group.key }))];

  return (
    <Modal opened onClose={onClose} title={titles[ask.kind]} centered data-testid="catalog-dialog">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (ready) confirm();
        }}
      >
        <Stack gap="sm">
          {chooseScope && (
            <Select
              label={t("dialog.where")}
              value={scope}
              onChange={(value) => { setScope(value === CATALOG_SCOPES.person ? CATALOG_SCOPES.person : CATALOG_SCOPES.team); }}
              data={[
                { value: CATALOG_SCOPES.team, label: t("scopes.team") },
                { value: CATALOG_SCOPES.person, label: t("scopes.me") },
              ]}
              allowDeselect={false}
            />
          )}
          {placed && (
            <>
              <Select label={t("dialog.folderKey")} value={inside === "" ? TOP : inside} onChange={(value) => { setInside(value === null || value === TOP ? "" : value); }} data={folders} allowDeselect={false} searchable />
              <TextInput label={t("dialog.name")} description={t("dialog.nameHelp")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} dir="ltr" data-autofocus />
            </>
          )}
          {ask.kind === "newFolder" && (
            <>
              <TextInput label={t("dialog.groupTitle")} value={groupTitle} onChange={(event) => { setGroupTitle(event.currentTarget.value); }} />
              <TextInput label={t("dialog.groupDescription")} value={groupDescription} onChange={(event) => { setGroupDescription(event.currentTarget.value); }} />
            </>
          )}
          {ask.kind === "use" && (
            <TextInput
              label={t("dialog.plan")}
              description={t("dialog.planHelp")}
              value={plan}
              onChange={(event) => { setPlan(event.currentTarget.value); }}
              list="catalog-plan-names"
              data-autofocus
            />
          )}
          {ask.kind === "use" && (
            <datalist id="catalog-plan-names">
              {(plans.data?.plans ?? []).map((candidate) => (
                <option key={candidate.key} value={candidate.name} />
              ))}
            </datalist>
          )}
          {ask.kind === "deleteEntry" && <Text size="sm">{shipped ? t("dialog.deleteShippedBody") : t("dialog.deleteEntryBody", { scope: t(`scopes.${scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team}`) })}</Text>}
          {ask.kind === "deleteFolder" && <Text size="sm">{t("dialog.deleteFolderBody")}</Text>}
          <Refusal error={send.error} />
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onClose}>
              {t("dialog.cancel")}
            </Button>
            <Button type="submit" {...(destructive && !shipped ? { color: "red" } : {})} disabled={!ready} loading={send.isPending}>
              {shipped ? t("dialog.hideInstead") : destructive ? t("dialog.delete") : t("dialog.confirm")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Modal>
  );
};
