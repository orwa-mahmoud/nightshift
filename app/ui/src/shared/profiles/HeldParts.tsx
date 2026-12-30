import { PROFILE_SKILLS } from "@contracts/catalogs";
import type { HeldProfile } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { useCatalogs } from "@shared/catalogs/api";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PartsEdit, PartsRead } from "./ProfileParts";

/** What a plan takes from its profile once and then holds itself, where its own page changes it. */
const HELD_BY_THE_PLAN = ["planContract", "planItem", "gates", PROFILE_SKILLS] as const;

/** How the parts of a copy are changed; left out where they can only be read. */
export interface HeldChange {
  readonly busy: boolean;
  /** Why the last change was not saved. */
  readonly problem: string | null;
  readonly onSave: (facts: Readonly<Record<string, string>>) => void;
}

/** The profile a plan or a shift was made from: what its own copy holds, and the fields that change it. One made before copies were kept says that it still follows the profile. */
export const HeldParts = ({ projectId, held, of, change }: Readonly<{ projectId: string; held: HeldProfile; of: "plan" | "shift"; change?: HeldChange }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const catalogs = useCatalogs(projectId).data?.catalogs ?? [];
  const [editing, setEditing] = useState(false);
  const canChange = change !== undefined && held.copied;
  return (
    <Stack gap="sm" align="stretch" maw={760} data-testid="held-profile" data-copied={held.copied}>
      <Text size="sm" c="dimmed">{t(`heldProfile.${held.copied ? "copied" : "named"}.${of}`, { profile: held.title })}</Text>
      {canChange && editing ? <PartsEdit entry={held} catalogs={catalogs} busy={change.busy} onSave={change.onSave} without={HELD_BY_THE_PLAN} /> : <PartsRead entry={held} catalogs={catalogs} />}
      {change?.problem != null && <StateView state={{ kind: "failed", message: change.problem }} />}
      {canChange && (
        <Button size="xs" variant="light" style={{ alignSelf: "flex-start" }} aria-expanded={editing} onClick={() => { setEditing(!editing); }}>
          {editing ? tCommon("actions.close") : t("heldProfile.change")}
        </Button>
      )}
    </Stack>
  );
};
