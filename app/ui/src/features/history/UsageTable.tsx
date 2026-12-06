import type { UsageTotals } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Stack, Title } from "@mantine/core";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { useTranslation } from "react-i18next";

export interface UsageRow {
  readonly key: string;
  readonly name: string;
  readonly totals: UsageTotals;
}

/** Time and tokens for one way of slicing usage: by project, run, model or teammate. */
export const UsageTable = ({ tableId, title, rows }: Readonly<{ tableId: string; title: string; rows: readonly UsageRow[] }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  return (
    <Stack gap={4}>
      <Title order={3} size="h4">
        {title}
      </Title>
      <CatalogTable<UsageRow>
        tableId={tableId}
        label={title}
        rows={rows}
        rowKey={(row) => row.key}
        columns={[
          { key: "name", header: t("columns.name"), sortable: true },
          { key: "working", header: t("columns.working"), accessor: (row) => format.duration(row.totals.workingSeconds) },
          { key: "paused", header: t("columns.paused"), accessor: (row) => format.duration(row.totals.pausedSeconds) },
          { key: "input", header: t("columns.input"), accessor: (row) => format.number(row.totals.input) },
          { key: "output", header: t("columns.output"), accessor: (row) => format.number(row.totals.output) },
        ]}
      />
    </Stack>
  );
};
