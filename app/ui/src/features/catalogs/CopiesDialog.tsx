import { NAMESPACES } from "@core/constants";
import { Alert, Button, Checkbox, Stack, Text } from "@mantine/core";
import { Refusal } from "@shared/catalogs/Refusal";
import { useCatalogTitle } from "@shared/catalogs/words";
import { useProjectNames } from "@shared/project-names";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type Copies, type ProjectEntry, useCleanCopies } from "./project-entries";

const idOf = ({ project, catalog, key }: ProjectEntry): string => JSON.stringify([project, catalog, key]);

/** Lists each copy a project holds and asks which to take away. One that reaches a team through Git is not chosen until the person does. */
export const CopiesDialog = ({ copies, onClose }: Readonly<{ copies: readonly Copies[]; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogTitle = useCatalogTitle();
  const names = useProjectNames();
  const clean = useCleanCopies();
  const all = copies.flatMap(({ entries }) => entries);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(all.filter(({ forTeam }) => !forTeam).map(idOf)));
  const going = copies.map((each) => ({ ...each, entries: each.entries.filter((entry) => chosen.has(idOf(entry))) })).filter(({ entries }) => entries.length > 0);
  const count = going.reduce((sum, { entries }) => sum + entries.length, 0);
  const toggle = (id: string) => {
    setChosen((now) => {
      const next = new Set(now);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };
  return (
    <Dialog opened onClose={onClose} title={t("copies.title")} size="lg" data-testid="copies-dialog">
      <Stack gap="md">
        <Text size="sm">{t("copies.body")}</Text>
        {copies.map(({ isCommon, entries }) => (
          <Stack key={entries.map(idOf).join(" ")} gap="xs">
            <Text size="sm" fw={600}>
              <bdi>{entries[0]?.title}</bdi> · {catalogTitle(entries[0]?.catalog ?? "")}
            </Text>
            <Text size="xs" c="dimmed">{t(isCommon ? "copies.same" : "copies.gathered")}</Text>
            {entries.map((entry) => (
              <ListRow key={idOf(entry)} testId="project-copy">
                <Checkbox size="sm" checked={chosen.has(idOf(entry))} disabled={clean.isPending} onChange={() => { toggle(idOf(entry)); }} label={names.get(entry.project) ?? entry.project} />
                <WrappedPath path={entry.location} />
                {entry.forTeam && <Text size="xs" c="orange">{t("copies.forTeam")}</Text>}
              </ListRow>
            ))}
          </Stack>
        ))}
        {all.some(({ forTeam }) => forTeam) && <Alert color="orange" variant="light">{t("copies.teamNote")}</Alert>}
        <DialogFooter note={<Refusal error={clean.error} />}>
          <Button variant="default" onClick={onClose} disabled={clean.isPending}>
            {t("dialog.cancel")}
          </Button>
          <Button color="red" disabled={count === 0} loading={clean.isPending} onClick={() => { clean.mutate(going, { onSuccess: onClose }); }}>
            {t("copies.remove", { count })}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
