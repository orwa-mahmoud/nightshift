import type { ShiftContract } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { ContractEditor } from "@shared/contract/ContractEditor";
import { SectionForm } from "@shared/contract/SectionForm";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { Blocks, PROSE } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import type { EditedList } from "@shared/plans/edited-list";
import { OpenFileLink } from "@shared/records/RecordReader";
import { Dialog } from "@shared/ui/Dialog";
import { QueryState } from "@shared/ui/QueryState";
import { SectionLabel } from "@shared/ui/Section";
import { IconPencil } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useShiftContract } from "../api";
import { ContractHistory } from "./ContractHistory";

/** What a shift goes by, each with a card, a dialog and a history of its own. */
export const TERMS = { contract: "contract", gates: "gates" } as const;
export type Terms = (typeof TERMS)[keyof typeof TERMS];

/** The gates of a shift as they are written; with a list to change them on they open in their form. */
const Gates = ({ list, gates }: Readonly<{ list: EditedList | null; gates: ShiftContract["gates"] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const [editing, setEditing] = useState(list !== null);
  const editButton = useOpenerFocus(editing);
  const blocks = useMemo(() => parseBlocks(gates.text), [gates.text]);
  if (editing && list !== null) return <SectionForm list={list} part="gates" section={gates} taken={[]} onClose={() => { setEditing(false); }} />;
  return (
    <Stack gap="sm">
      {list !== null && (
        <Group justify="flex-end">
          <Button ref={editButton} size="xs" variant="light" leftSection={<IconPencil size={14} />} onClick={() => { setEditing(true); }}>
            {tPlans("changeRoles")}
          </Button>
        </Group>
      )}
      {blocks.length === 0 ? <Text size="sm" c="dimmed">{t("terms.gates.none")}</Text> : <Text component="div" size="sm"><Blocks blocks={blocks} context={PROSE} /></Text>}
    </Stack>
  );
};

/** The contract of a shift, or its gates: what it says now, to be read or changed, and under it every change of it. */
export const TermsDialog = ({ terms, projectId, shiftId, list, opened, onClose }: Readonly<{ terms: Terms; projectId: string; shiftId: string; /** What it is changed on; null to read it. */ list: EditedList | null; opened: boolean; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const contract = useShiftContract(projectId, shiftId, opened);
  const { data } = contract;
  return (
    <Dialog opened={opened} onClose={onClose} title={t(`terms.${terms}.title`)} size="xl">
      <QueryState isPending={contract.isPending} error={contract.error} hasData={data !== undefined} onRetry={() => void contract.refetch()}>
        {data !== undefined && (
          <Stack gap="lg" data-testid="terms" data-terms={terms}>
            {terms === TERMS.contract ? <ContractEditor list={list} opening={data.opening} sections={data.sections} /> : <Gates list={list} gates={data.gates} />}
            <Stack gap="sm">
              <SectionLabel>{t("terms.changes")}</SectionLabel>
              <ContractHistory changes={data.history === null ? null : data.history[terms]} />
            </Stack>
            {terms === TERMS.contract && <Group><OpenFileLink projectId={projectId} path={data.path} /></Group>}
          </Stack>
        )}
      </QueryState>
    </Dialog>
  );
};
