import type { ContractChanges, ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Text, Tooltip } from "@mantine/core";
import { useFormat } from "@shared/format";
import { ListCard } from "@shared/table/CardTitle";
import { type Icon, IconChecklist, IconEye, IconFileText, IconPencil } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { shiftEdited } from "../item-changes";
import { useChangedBy } from "../use-changed-by";
import { TERMS, type Terms, TermsDialog } from "./TermsDialog";
import classes from "./terms-card.module.css";

const ICONS: Readonly<Record<Terms, Icon>> = { [TERMS.contract]: IconFileText, [TERMS.gates]: IconChecklist };

/** How often something changed since the shift began, when last and by whom; nothing where no change is kept. */
const useChangesSaid = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const changedBy = useChangedBy();
  return (changes: ContractChanges | undefined): string | null => {
    if (changes === undefined) return null;
    const { count, last } = changes;
    if (last === null) return t("terms.never");
    return `${t("terms.changed", { count })} · ${t("terms.last", { when: format.shortDateTime(last.at), who: changedBy(last.by) })}`;
  };
};

/** One way into what a card holds, as an icon that is named on hover and to a screen reader. */
const Way = ({ icon: Mark, label, of, onOpen }: Readonly<{ icon: Icon; label: string; of: string; onOpen: () => void }>) => (
  <Tooltip label={label}>
    <ActionIcon variant="light" size={36} radius="xl" aria-label={`${label}: ${of}`} aria-haspopup="dialog" onClick={onOpen}>
      <Mark size={18} />
    </ActionIcon>
  </Tooltip>
);

/** The contract of a shift, or its gates, as a card over the full width: the eye opens it to be read and looked back on, and the pencil, while the shift runs or is paused, to be changed. */
export const TermsCard = ({ terms, projectId, shift }: Readonly<{ terms: Terms; projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const said = useChangesSaid();
  const [opened, setOpened] = useState(false);
  const [editing, setEditing] = useState(false);
  const { contractChanges } = shift;
  if (contractChanges === undefined) return null;
  const list = shiftEdited(projectId, shift);
  const changes = said(contractChanges?.[terms]);
  const Mark = ICONS[terms];
  const title = t(`terms.${terms}.title`);
  const open = (toChange: boolean) => {
    setEditing(toChange);
    setOpened(true);
  };
  return (
    <>
      <ListCard onOpen={() => { open(false); }} data-testid="terms-card" data-terms={terms}>
        <div className={classes.card}>
          <span className={classes.icon} aria-hidden><Mark size={22} /></span>
          <div className={classes.says}>
            <Text component="h2" fw={600} m={0}>{title}</Text>
            <Text size="sm" c="dimmed">{t(`terms.${terms}.about`)}</Text>
            {changes !== null && <Text size="xs" c="dimmed">{changes}</Text>}
          </div>
          <Group gap="xs" wrap="nowrap">
            <Way icon={IconEye} label={t(`terms.${terms}.read`)} of={title} onOpen={() => { open(false); }} />
            {list !== null && <Way icon={IconPencil} label={t(`terms.${terms}.change`)} of={title} onOpen={() => { open(true); }} />}
          </Group>
        </div>
      </ListCard>
      <TermsDialog terms={terms} projectId={projectId} shiftId={shift.id} list={editing ? list : null} opened={opened} onClose={() => { setOpened(false); }} />
    </>
  );
};
