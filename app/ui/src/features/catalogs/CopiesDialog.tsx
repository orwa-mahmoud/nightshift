import { type CatalogCopy, COPY_FATES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Checkbox, Stack, Text } from "@mantine/core";
import { useRemoveCopies } from "@shared/catalogs/api";
import { CopyName, isUnneeded } from "@shared/catalogs/copies";
import { Refusal } from "@shared/catalogs/Refusal";
import { useProjectNames } from "@shared/project-names";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { useState } from "react";
import { useTranslation } from "react-i18next";

const idOf = ({ projectId, id }: CatalogCopy): string => JSON.stringify([projectId, id]);

/** The copies of one thing that share a fate, together. */
const grouped = (copies: readonly CatalogCopy[]): readonly (readonly CatalogCopy[])[] => {
  const groups = new Map<string, CatalogCopy[]>();
  for (const copy of copies) {
    const key = JSON.stringify([copy.id, copy.fate]);
    groups.set(key, [...(groups.get(key) ?? []), copy]);
  }
  return [...groups.values()];
};

/** Lists each copy a project holds and asks which to take away, then names what differs and stays. One that reaches a team through Git is not chosen until the person does. */
export const CopiesDialog = ({ copies, onClose }: Readonly<{ copies: readonly CatalogCopy[]; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const names = useProjectNames();
  const remove = useRemoveCopies();
  const unneeded = copies.filter(isUnneeded);
  const staying = copies.filter((copy) => !isUnneeded(copy));
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(unneeded.filter(({ forTeam }) => !forTeam).map(idOf)));
  const going = unneeded.filter((copy) => chosen.has(idOf(copy)));
  const toggle = (id: string) => {
    setChosen((now) => {
      const next = new Set(now);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };
  const nameOf = (id: string): string => names.get(id) ?? id;
  return (
    <Dialog opened onClose={onClose} title={t("copies.title")} size="lg" data-testid="copies-dialog">
      <Stack gap="md">
        <Text size="sm">{t("copies.body")}</Text>
        {grouped(unneeded).map((same) => {
          const [first] = same;
          return first !== undefined && (
            <Stack key={same.map(idOf).join(" ")} gap="xs">
              <Text component="div" size="sm" fw={600}><CopyName copy={first} /></Text>
              <Text size="xs" c="dimmed">{t(first.fate === COPY_FATES.shared ? "copies.same" : "copies.gathered")}</Text>
              {same.map((copy) => (
                <ListRow key={idOf(copy)} testId="project-copy">
                  <Checkbox size="sm" checked={chosen.has(idOf(copy))} disabled={remove.isPending} onChange={() => { toggle(idOf(copy)); }} label={nameOf(copy.projectId)} />
                  {copy.location !== null && <WrappedPath path={copy.location} />}
                  {copy.forTeam && <Text size="xs" c="orange">{t("copies.forTeam")}</Text>}
                </ListRow>
              ))}
            </Stack>
          );
        })}
        {unneeded.some(({ forTeam }) => forTeam) && <Alert color="orange" variant="light">{t("copies.teamNote")}</Alert>}
        {staying.length > 0 && (
          <Stack gap="xs">
            <Text size="sm" fw={600}>{t("copies.stays")}</Text>
            <Text size="xs" c="dimmed">{t("copies.staysSays")}</Text>
            {staying.map((copy) => (
              <ListRow key={idOf(copy)} testId="project-own">
                <Text component="div" size="sm">{nameOf(copy.projectId)}: <CopyName copy={copy} /></Text>
              </ListRow>
            ))}
          </Stack>
        )}
        <DialogFooter note={<Refusal error={remove.error} />}>
          <Button variant="default" onClick={onClose} disabled={remove.isPending}>
            {t("dialog.cancel")}
          </Button>
          <Button color="red" disabled={going.length === 0} loading={remove.isPending} onClick={() => { remove.mutate(going.map(({ projectId, id }) => ({ projectId, id })), { onSuccess: onClose }); }}>
            {t("copies.remove", { count: going.length })}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
