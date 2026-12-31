import type { ContractChanges, ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { LineCard } from "@shared/ui/LineCard";
import { type Icon, IconChecklist, IconFileText } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { shiftEdited } from "../item-changes";
import { useChangedBy } from "../use-changed-by";
import { TERMS, type Terms, TermsDialog } from "./TermsDialog";

const ICONS: Readonly<Record<Terms, Icon>> = { [TERMS.contract]: IconFileText, [TERMS.gates]: IconChecklist };

/** How often something changed since the shift began, when last and by whom. */
const useChangesSaid = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const changedBy = useChangedBy();
  return (changes: ContractChanges | null): string => {
    if (changes === null) return t("terms.unkept");
    const { count, last } = changes;
    if (last === null) return t("terms.never");
    return `${t("terms.changed", { count })} · ${t("terms.last", { when: format.shortDateTime(last.at), who: changedBy(last.by) })}`;
  };
};

/** The contract and the gates of a shift, each a low line above its items that opens it to be read, changed while the shift runs or is paused, and looked back on. */
export const ContractCards = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const said = useChangesSaid();
  const [opened, setOpened] = useState<Terms | null>(null);
  const { contractChanges } = shift;
  if (contractChanges === undefined) return null;
  const list = shiftEdited(projectId, shift);
  return (
    <>
      {Object.values(TERMS).map((terms) => (
        <LineCard key={terms} icon={ICONS[terms]} title={t(`terms.${terms}.title`)} action={t(`terms.${terms}.${list === null ? "read" : "change"}`)} onOpen={() => { setOpened(terms); }} data-testid="terms-card" data-terms={terms}>
          <Text size="sm" c="dimmed">{t(`terms.${terms}.about`)}</Text>
          <Text size="sm" c="dimmed">{said(contractChanges === null ? null : contractChanges[terms])}</Text>
        </LineCard>
      ))}
      {Object.values(TERMS).map((terms) => <TermsDialog key={terms} terms={terms} projectId={projectId} shiftId={shift.id} list={list} opened={opened === terms} onClose={() => { setOpened(null); }} />)}
    </>
  );
};
