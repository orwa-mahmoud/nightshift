import type { NamingRecord } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Button } from "@mantine/core";
import type { Where } from "@shared/ui/parts";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { type FoundRecord, RecordChoice } from "./RecordChoice";

/** What can be done with the chosen records. */
const actionsFor = (label: string, busy: boolean, onClean: (paths: readonly string[]) => void) => (picked: readonly FoundRecord[]): ReactNode => (
  <Button size="xs" loading={busy} disabled={picked.length === 0} onClick={() => { onClean(picked.map(({ path }) => path)); }}>
    {label}
  </Button>
);

/** What names the person's computer in the records others get, and the person's choice of which to clean. Nothing shows when none does. */
export const NamingList = ({ naming, where, busy, onClean }: Readonly<{ naming: readonly NamingRecord[]; where: Where; busy: boolean; onClean: (paths: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const holds = (one: NamingRecord) => [...(one.paths ? [t("sharing.naming.path")] : []), ...(one.conversations > 0 ? [t("sharing.naming.conversations", { count: one.conversations })] : [])];
  return (
    <RecordChoice
      title={t("sharing.naming.title")}
      intro={t("sharing.naming.intro")}
      color="orange"
      records={naming.map((one) => ({ path: one.path, holds: holds(one), fixed: one.fixed }))}
      canChoose={({ fixed }) => fixed === null}
      choose={(path) => t("sharing.naming.choose", { path })}
      where={where}
      testId="sharing-naming"
      actions={actionsFor(t("sharing.naming.clean"), busy, onClean)}
    />
  );
};
