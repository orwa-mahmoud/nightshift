import type { PlanTemplate } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** What a new plan takes, by catalog key. */
export interface PlanPicks {
  readonly contract: string;
  readonly itemTemplate: string;
}

/** The key of the entry in use, the one offered first; empty when the catalog holds none. */
const inUse = (all: readonly PlanTemplate[]): string => (all.find((entry) => entry.inUse) ?? all[0])?.key ?? "";

/** Whether a person picks before a new plan starts: one of its catalogs holds more than one entry. */
export const asksForPicks = (contracts: readonly PlanTemplate[], items: readonly PlanTemplate[]): boolean => contracts.length > 1 || items.length > 1;

/**
 * Asks which plan contract and which plan item template a new plan starts from, each with the one in
 * use already chosen. A catalog with a single entry is not asked about: that entry is used.
 */
export const NewPlanDialog = ({ opened, onClose, contracts, items, onStart, busy }: Readonly<{
  opened: boolean;
  onClose: () => void;
  contracts: readonly PlanTemplate[];
  items: readonly PlanTemplate[];
  onStart: (picks: PlanPicks) => void;
  busy: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [contract, setContract] = useState(() => inUse(contracts));
  const [itemTemplate, setItemTemplate] = useState(() => inUse(items));
  const choices = (all: readonly PlanTemplate[]) => all.map((entry) => ({ value: entry.key, label: entry.title }));
  return (
    <Dialog opened={opened} onClose={onClose} title={t("new.choose.title")} radius="lg">
      <Stack gap="sm" data-testid="new-plan-dialog">
        <Text size="sm" c="dimmed">
          {t("new.choose.hint")}
        </Text>
        {contracts.length > 1 && (
          <Select label={t("new.choose.contract")} data={choices(contracts)} value={contract} onChange={(value) => { setContract(value ?? inUse(contracts)); }} allowDeselect={false} comboboxProps={{ withinPortal: false }} />
        )}
        {items.length > 1 && (
          <Select label={t("new.choose.items")} data={choices(items)} value={itemTemplate} onChange={(value) => { setItemTemplate(value ?? inUse(items)); }} allowDeselect={false} comboboxProps={{ withinPortal: false }} />
        )}
        <Group justify="flex-end">
          <Button loading={busy} onClick={() => { onStart({ contract, itemTemplate }); }}>
            {t("new.label")}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};
