import { ACTION_KINDS } from "@contracts/catalog";
import type { ShiftActionReceipt, ShiftDetail, ShiftLeaves, ShiftSummary } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, type ButtonProps, List, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { parseInline, plainText } from "@shared/markdown/parse";
import { projectShiftPath } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive } from "@tabler/icons-react";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useRoleCounts } from "./AgentsAtWork";
import { fileShift } from "./api";
import { type AtWork, headcount } from "./at-work";
import { isArchivable, isPaused, isUnended, owesEvidence } from "@shared/shifts/standing";
import { StopShift } from "./StopShift";

/** The catalog action that archives the shift whose page is open. */
export const ARCHIVE_KEY = "shift.archive";

/** What an archived shift's open work was carried to, and the lists that show it, read again after any archiving. */
export const refreshAfterArchiving = (queryClient: QueryClient, projectId: string) => {
  for (const queryKey of [QUERY_KEYS.shifts(projectId), QUERY_KEYS.history(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.decisions(projectId), QUERY_KEYS.findings(projectId)]) void queryClient.invalidateQueries({ queryKey });
};

/** Archives `shifts` one after another, as the filing takes the project's lock for each; the first refusal stops the rest and is what the caller hears. */
export const archiveShifts = async (projectId: string, shiftIds: readonly string[]): Promise<ShiftActionReceipt[]> => {
  const receipts: ShiftActionReceipt[] = [];
  for (const shiftId of shiftIds) receipts.push(await fileShift(projectId, shiftId));
  return receipts;
};

/** The open work of `shifts` added up; null when any of them could not be read. */
const leftOpen = (shifts: readonly ShiftSummary[]): ShiftLeaves | null =>
  shifts.reduce<ShiftLeaves | null>(
    (sum, shift) => (sum === null || shift.leaves === null ? null : { items: sum.items + shift.leaves.items, decisions: sum.decisions + shift.leaves.decisions, findings: sum.findings + shift.leaves.findings }),
    { items: 0, decisions: 0, findings: 0 },
  );

/** What archiving `shifts` leaves open and where it goes: only the kinds there are, with their counts, or one line when there is nothing. */
const LeftOpen = ({ shifts }: Readonly<{ shifts: readonly ShiftSummary[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const many = shifts.length > 1;
  const open = leftOpen(shifts);
  const lacking = shifts.reduce((sum, { evidenceMissing }) => sum + (evidenceMissing?.length ?? 0), 0);
  const lines = open === null ? [] : (["items", "decisions", "findings"] as const).filter((kind) => open[kind] > 0).map((kind) => ({ kind, number: open[kind] }));
  return (
    <Stack gap="xs" data-testid="archive-leaves">
      {open === null && <Text size="sm">{t("archiving.unknown")}</Text>}
      {open !== null && lines.length === 0 && <Text size="sm">{t(many ? "archiving.nothingOpenMany" : "archiving.nothingOpen")}</Text>}
      {lines.length > 0 && (
        <>
          <Text size="sm">{t(many ? "archiving.beforeMany" : "archiving.before")}</Text>
          <List size="sm" spacing={4}>
            {lines.map(({ kind, number }) => (
              <List.Item key={kind}>{t(`archiving.${kind}`, { number })}</List.Item>
            ))}
          </List>
        </>
      )}
      {lacking > 0 && <Text size="sm">{t("evidenceMissing.count", { number: lacking })}</Text>}
      {shifts.some((shift) => isPaused(shift) || owesEvidence(shift)) && <Text size="sm">{t("archiving.after")}</Text>}
    </Stack>
  );
};

/** Asks once before `shifts` move to the Archive, saying what they really leave open. */
export const ArchiveDialog = ({ opened, shifts, onClose, onConfirm }: Readonly<{ opened: boolean; shifts: readonly ShiftSummary[]; onClose: () => void; onConfirm: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [only] = shifts;
  return (
    <ConfirmDialog
      opened={opened}
      title={shifts.length === 1 && only !== undefined ? t("archiving.title", { title: plainText(parseInline(only.title)) }) : t("archiving.titleMany", { number: shifts.length })}
      action={t("archiving.label")}
      onClose={onClose}
      onConfirm={onConfirm}
      body={<LeftOpen shifts={shifts} />}
    />
  );
};

/** The Archive button of one shift, which asks through `onArchive`. Nothing for a shift that cannot be archived. */
export const ArchiveButton = ({ shift, onArchive, ...button }: Readonly<Omit<ButtonProps, "children" | "onClick"> & { shift: ShiftSummary; onArchive: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (!isArchivable(shift)) return null;
  return (
    <Button
      variant="default"
      leftSection={<IconArchive size={16} />}
      data-testid="archive-shift"
      {...button}
      onClick={(event) => {
        event.stopPropagation();
        onArchive();
      }}
    >
      {t("archiving.label")}
    </Button>
  );
};

/** What a shift with no item left open waits for before it can be archived: that somebody ends it. It says who is still at work on it, and stops it right there. */
const EndFirst = ({ projectId, shift, work }: Readonly<{ projectId: string; shift: ShiftDetail; work: AtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const counts = useRoleCounts();
  return (
    <Section title={t("archiving.label")}>
      <Stack gap="sm" data-testid="end-first">
        <Text size="sm" c="dimmed">
          {t("archiving.unended")}
        </Text>
        {headcount(work) > 0 && <Text size="sm">{t("archiving.stillAtWork", { agents: counts(work) })}</Text>}
        <StopShift projectId={projectId} shift={shift} work={work} />
      </Stack>
    </Section>
  );
};

/** Archiving the shift whose page is open: a finished one, or a paused one instead of going on with it, with what it leaves open said first. One that nobody ended yet is stopped here first. Nothing for any other shift. */
export const ArchiveShift = ({ projectId, shift, work }: Readonly<{ projectId: string; shift: ShiftDetail; /** Who works on it at this moment. */ work: AtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const archivable = isArchivable(shift);
  useAction(
    () => ({
      descriptor: {
        key: ARCHIVE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Archive the open shift, finished or paused: its unfinished items become drafts, its open decisions and findings go to the project, and its folder moves to the Archive. A paused shift cannot be resumed afterwards. A shift at work is stopped first.",
        on: { projectId, shiftId: shift.id },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => archivable,
      // What was carried stays carried when the rest could not be archived, so every list is read again either way.
      run: () =>
        fileShift(projectId, shift.id)
          .then(async (receipt) => {
            // The page follows the shift to the address it has in the Archive.
            await navigate(projectShiftPath(projectId, receipt.shiftId), { replace: true });
            return receipt;
          })
          .finally(() => { refreshAfterArchiving(queryClient, projectId); }),
    }),
    [projectId, shift.id, archivable, queryClient, navigate],
  );
  if (isUnended(shift)) return <EndFirst projectId={projectId} shift={shift} work={work} />;
  if (!archivable) return null;
  return (
    <Section title={t("archiving.label")}>
      <Stack gap="sm" data-testid="archive-section">
        <Text size="sm" c="dimmed">
          {t(isPaused(shift) ? "archiving.aboutPaused" : "archiving.aboutFinished")}
        </Text>
        <ArchiveButton shift={shift} loading={busy !== null} onArchive={() => { setAsking(true); }} />
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
      <ArchiveDialog opened={asking} shifts={[shift]} onClose={() => { setAsking(false); }} onConfirm={() => { call(ARCHIVE_KEY, {}); }} />
    </Section>
  );
};
