import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Button } from "@mantine/core";
import { PickedBar } from "@shared/ui/PickedBar";
import { IconArchive, IconClipboardPlus } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** What can be done with the chosen drafts together. */
export const PickedDrafts = ({ drafts, onClear, onDrop, onPlan }: Readonly<{ drafts: readonly Draft[]; onClear: () => void; onDrop: () => void; onPlan: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  return (
    <PickedBar count={t("pick.count", { number: drafts.length })} clear={t("pick.clear")} onClear={onClear}>
      <Button size="compact-sm" variant="light" leftSection={<IconArchive size={14} />} onClick={onDrop}>
        {t("actions.drop")}
      </Button>
      <Button size="compact-sm" leftSection={<IconClipboardPlus size={14} />} onClick={onPlan}>
        {t("actions.toPlan")}
      </Button>
    </PickedBar>
  );
};
