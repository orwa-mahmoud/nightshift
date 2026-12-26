import type { Draft, LabelsResponse } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Chip, Group, Input, Stack } from "@mantine/core";
import { useActiveLabels } from "@shared/labels/active-labels";
import { LabelFilters } from "@shared/labels/LabelFilters";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, ShapeTools } from "@shared/table/TableTools";
import { InPageBar } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { ALL_STATES, type DraftFilter, STATE_CHOICES } from "./use-draft-filter";

/** What the filter leaves in the list of drafts now, in the words the window of filters gives it. */
const useActiveDraftFilters = (filter: DraftFilter, labels: LabelsResponse): ListFilters => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const labelled = useActiveLabels(labels, filter.labels, filter.narrow);
  const active = [
    ...activeWhen(filter.state !== ALL_STATES, () => ({ id: "state", name: tCommon("tableTools.state"), value: t(`state.${filter.state}`), remove: () => { filter.show(ALL_STATES); } })),
    ...labelled,
  ];
  return { active, clear: active.length === 0 ? undefined : filter.clear };
};

/** The choices of which drafts the list shows. */
export const DraftFilters = ({ filter, drafts, labels }: Readonly<{ filter: DraftFilter; drafts: readonly Draft[]; labels: LabelsResponse }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const active = useActiveDraftFilters(filter, labels);
  return (
    <>
      <InPageBar slot="tools">
        <ShapeTools>
          <FilterPopover filters={active}>
            <Stack gap="sm" w={260}>
              <Input.Wrapper label={t("filter")} labelElement="div">
                <Chip.Group value={filter.state} onChange={filter.show}>
                  <Group gap={6} role="group" aria-label={t("filter")}>
                    {STATE_CHOICES.map((choice) => (
                      <Chip key={choice} value={choice} size="sm" variant="light">
                        {t(`state.${choice}`)}
                      </Chip>
                    ))}
                  </Group>
                </Chip.Group>
              </Input.Wrapper>
              <LabelFilters labels={labels} records={drafts} filter={filter.labels} onChange={filter.narrow} />
            </Stack>
          </FilterPopover>
        </ShapeTools>
      </InPageBar>
      <ActiveFilters filters={active} />
    </>
  );
};
