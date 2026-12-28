import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Select, Stack, Text } from "@mantine/core";
import type { CatalogPlace } from "@shared/catalogs/scopes";
import { useProjectNames } from "@shared/project-names";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CopiesDialog } from "./CopiesDialog";
import { useProjectEntries } from "./project-entries";

/** Stands for the catalogs of every project in the picker, where a project is named by its id. */
const EVERY_PROJECT = "every-project";
const PICKER_WIDTH = 320;

/** Whose catalogs the page shows: the ones every project reads, or those as one project reads them, its own entries among them. It also names the copies projects hold that nothing needs. */
export const PlacePicker = ({ place, onPlace }: Readonly<{ place: CatalogPlace; onPlace: (place: CatalogPlace) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const names = useProjectNames();
  const projects = useProjects().data;
  const ready = useMemo(() => readyProjects(projects), [projects]);
  const held = useProjectEntries(ready).data;
  const [cleaning, setCleaning] = useState(false);
  const own = place === null ? 0 : (held?.byProject.get(place) ?? 0);
  const copies = held?.copies ?? [];
  const labelOf = (id: string): string => {
    const name = names.get(id) ?? id;
    const count = held?.byProject.get(id) ?? 0;
    return count === 0 ? name : t("place.withOwn", { project: name, count });
  };
  const says = (): string => {
    if (place === null) return t("place.everySays");
    return own === 0 ? t("place.noneOwn") : t("place.ownSays", { count: own });
  };
  return (
    <Stack gap="sm">
      <Group gap="md" align="flex-end">
        <Select
          w={PICKER_WIDTH}
          label={t("place.label")}
          value={place ?? EVERY_PROJECT}
          onChange={(next) => { onPlace(next === null || next === EVERY_PROJECT ? null : next); }}
          data={[{ value: EVERY_PROJECT, label: t("place.every") }, ...ready.map(({ id }) => ({ value: id, label: labelOf(id) }))]}
          allowDeselect={false}
          searchable
          data-testid="catalog-place"
        />
        <Text size="sm" c="dimmed" style={{ flex: "1 1 280px" }}>{says()}</Text>
      </Group>
      {copies.length > 0 && (
        <Alert color="blue" variant="light" title={t("copies.found", { count: copies.reduce((sum, { entries }) => sum + entries.length, 0) })} data-testid="copies-found">
          <Stack gap="sm" align="flex-start">
            <Text size="sm">{t("copies.foundSays")}</Text>
            <Button size="xs" variant="light" onClick={() => { setCleaning(true); }}>{t("copies.look")}</Button>
          </Stack>
        </Alert>
      )}
      {cleaning && copies.length > 0 && <CopiesDialog copies={copies} onClose={() => { setCleaning(false); }} />}
    </Stack>
  );
};
