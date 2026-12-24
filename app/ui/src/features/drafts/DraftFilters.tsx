import type { Draft, LabelsResponse } from "@contracts/drafts";
import { DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Chip, Group, Input, Stack } from "@mantine/core";
import { LabelFilters } from "@shared/labels/LabelFilters";
import { FilterPopover } from "@shared/table/TableTools";
import { useTranslation } from "react-i18next";
import { type DraftFilter, STATE_CHOICES } from "./use-draft-filter";

/** The choices of which drafts the list shows. */
export const DraftFilters = ({ filter, drafts, labels }: Readonly<{ filter: DraftFilter; drafts: readonly Draft[]; labels: LabelsResponse }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  return (
    <FilterPopover active={filter.isLabelled || filter.state !== DRAFT_STATES.open}>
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
  );
};
