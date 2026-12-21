import type { PlanProfile, PlanTemplate } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** What a new plan takes, by catalog key; the profile only when it is not the one in use. */
export interface PlanPicks {
  readonly contract: string;
  readonly itemTemplate: string;
  readonly profile: string | null;
}

/** The key of the entry in use, the one offered first; empty when the catalog holds none. */
const inUse = (all: readonly { key: string; inUse: boolean }[]): string => (all.find((entry) => entry.inUse) ?? all[0])?.key ?? "";

/** Whether a person picks before a new plan starts: one of its catalogs holds more than one entry. */
export const asksForPicks = (contracts: readonly PlanTemplate[], items: readonly PlanTemplate[], profiles: readonly PlanProfile[] = []): boolean =>
  contracts.length > 1 || items.length > 1 || profiles.length > 1;

/** `wanted` when the catalog holds it, else `fallback`. */
const held = (all: readonly PlanTemplate[], wanted: string | null, fallback: string): string =>
  wanted !== null && all.some((entry) => entry.key === wanted) ? wanted : fallback;

/**
 * Asks which profile, plan contract and plan item template a new plan starts from, each with the one
 * in use already chosen. A catalog with a single entry is not asked about: that entry is used.
 * Choosing a profile chooses the contract and item template it picks, which can still be changed.
 */
export const NewPlanDialog = ({ opened, onClose, contracts, items, profiles = [], onStart, busy }: Readonly<{
  opened: boolean;
  onClose: () => void;
  contracts: readonly PlanTemplate[];
  items: readonly PlanTemplate[];
  profiles?: readonly PlanProfile[];
  onStart: (picks: PlanPicks) => void;
  busy: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const projectProfile = inUse(profiles);
  const firstProfile = profiles.find((entry) => entry.key === projectProfile);
  const [profile, setProfile] = useState(projectProfile);
  const [contract, setContract] = useState(() => held(contracts, firstProfile?.contract ?? null, inUse(contracts)));
  const [itemTemplate, setItemTemplate] = useState(() => held(items, firstProfile?.itemTemplate ?? null, inUse(items)));
  const choices = (all: readonly { key: string; title: string }[]) => all.map((entry) => ({ value: entry.key, label: entry.title }));
  const chooseProfile = (key: string) => {
    setProfile(key);
    const picked = profiles.find((entry) => entry.key === key);
    setContract((now) => held(contracts, picked?.contract ?? null, now));
    setItemTemplate((now) => held(items, picked?.itemTemplate ?? null, now));
  };
  return (
    <Dialog opened={opened} onClose={onClose} title={t("new.choose.title")} radius="lg">
      <Stack gap="sm" data-testid="new-plan-dialog">
        <Text size="sm" c="dimmed">
          {t("new.choose.hint")}
        </Text>
        {profiles.length > 1 && (
          <Select label={t("new.choose.profile")} data={choices(profiles)} value={profile} onChange={(value) => { chooseProfile(value ?? projectProfile); }} allowDeselect={false} comboboxProps={{ withinPortal: false }} />
        )}
        {contracts.length > 1 && (
          <Select label={t("new.choose.contract")} data={choices(contracts)} value={contract} onChange={(value) => { setContract(value ?? inUse(contracts)); }} allowDeselect={false} comboboxProps={{ withinPortal: false }} />
        )}
        {items.length > 1 && (
          <Select label={t("new.choose.items")} data={choices(items)} value={itemTemplate} onChange={(value) => { setItemTemplate(value ?? inUse(items)); }} allowDeselect={false} comboboxProps={{ withinPortal: false }} />
        )}
        <Group justify="flex-end">
          <Button loading={busy} onClick={() => { onStart({ contract, itemTemplate, profile: profile === projectProfile ? null : profile }); }}>
            {t("new.label")}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};
