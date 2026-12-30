import { useShown } from "@shared/hooks/use-shown";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ArchiveRequest, ShiftActionReceipt, ShiftDetail, ShiftSummary } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Box, Button, type ButtonProps, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { projectShiftPath } from "@shared/project-tabs";
import { bringIntoView } from "@shared/ui/bring-into-view";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive } from "@tabler/icons-react";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useRoleCounts } from "./AgentsAtWork";
import { fileShift } from "./api";
import { requestArgument, requestFields } from "./archive-choices";
import { ArchiveDialog } from "./ArchiveDialog";
import { ArchiveDidNotWork, ArchiveStopped, type ArchiveStop, stopOf } from "./ArchiveDidNotWork";
import { type AtWork, headcount } from "./at-work";
import { isArchivable, isPaused, isUnended } from "@shared/shifts/standing";
import { StopShift } from "./StopShift";

/** The catalog action that archives the shift whose page is open. */
const ARCHIVE_KEY = "shift.archive";

/** What an archived shift's open work was carried to, and the lists that show it, read again after any archiving. */
export const refreshAfterArchiving = (queryClient: QueryClient, projectId: string) => {
  for (const queryKey of [QUERY_KEYS.shifts(projectId), QUERY_KEYS.history(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.decisions(projectId), QUERY_KEYS.findings(projectId), QUERY_KEYS.leftWorktrees(projectId), QUERY_KEYS.running(projectId), QUERY_KEYS.projectStorage(projectId)]) void queryClient.invalidateQueries({ queryKey });
};

/** Archives shifts one after another, each with what `requests` holds for it by its id, as the filing takes the project's lock for each; `onFiled` hears of each one filed, and the first refusal stops the rest and is what the caller hears. */
export const archiveShifts = async (projectId: string, shiftIds: readonly string[], requests: ReadonlyMap<string, ArchiveRequest>, onFiled: (receipt: ShiftActionReceipt) => void): Promise<ShiftActionReceipt[]> => {
  const receipts: ShiftActionReceipt[] = [];
  const filed: string[] = [];
  for (const [index, shiftId] of shiftIds.entries()) {
    try {
      const receipt = await fileShift(projectId, shiftId, requests.get(shiftId) ?? {});
      receipts.push(receipt);
      onFiled(receipt);
      filed.push(shiftId);
    } catch (cause) {
      throw new ArchiveStopped(stopOf(cause, shiftId, shiftIds.slice(index), filed), cause);
    }
  }
  return receipts;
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
        {headcount(work) > 0 && <Text size="sm">{t("archiving.stillAtWork", { agents: counts(work).join(" · ") })}</Text>}
        <StopShift projectId={projectId} shift={shift} work={work} />
      </Stack>
    </Section>
  );
};

/** Archiving the shift whose page is open: a finished one, or a paused one instead of going on with it, with what it leaves open said first. One that nobody ended yet is stopped here first. Nothing for any other shift. */
export const ArchiveShift = ({ projectId, shift, work, asking, onAsking }: Readonly<{ projectId: string; shift: ShiftDetail; /** Who works on it at this moment. */ work: AtWork; /** Whether its question is open, which the page's own menu opens too. */ asking: boolean; onAsking: (asking: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const isShown = useShown();
  const { call, busy, error } = useClick();
  const [stop, setStop] = useState<ArchiveStop | null>(null);
  const archivable = isArchivable(shift);
  useAction(
    () => ({
      descriptor: {
        key: ARCHIVE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Archive the open shift, finished or paused: each unfinished item becomes a draft or is closed as already done or not needed, each open decision is kept open in the project or answered first, open findings go to the project, and its folder moves to the Archive. A paused shift cannot be resumed afterwards. Nothing moves while an item or decision has no choice: ask the person about each. A shift at work is stopped first.",
        on: { projectId, shiftId: shift.id },
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: requestFields([shift]), required: [], additionalProperties: false },
      },
      isAvailable: () => archivable,
      // What was carried stays carried when the rest could not be archived, so every list is read again either way.
      run: async (args) => {
        setStop(null);
        try {
          const receipt = await fileShift(projectId, shift.id, requestArgument(args));
          // The page follows the shift to the address it has in the Archive.
          if (isShown()) await navigate(projectShiftPath(projectId, receipt.shiftId), { replace: true });
          return receipt;
        } catch (cause) {
          setStop(stopOf(cause, shift.id, [shift.id], []));
          throw cause;
        } finally {
          refreshAfterArchiving(queryClient, projectId);
        }
      },
    }),
    [projectId, shift.id, shift.leaves, archivable, queryClient, navigate],
  );
  if (isUnended(shift)) return <EndFirst projectId={projectId} shift={shift} work={work} />;
  if (!archivable) return null;
  return (
    <Section title={t("archiving.label")}>
      <Stack gap="sm" data-testid="archive-section">
        <Text size="sm" c="dimmed">
          {t(isPaused(shift) ? "archiving.aboutPaused" : "archiving.aboutFinished")}
        </Text>
        <ArchiveButton shift={shift} loading={busy !== null} onArchive={() => { onAsking(true); }} />
        {error !== null && (
          <Box ref={bringIntoView}>
            {stop === null ? <StateView state={{ kind: "failed", message: error }} /> : <ArchiveDidNotWork projectId={projectId} stop={stop} shifts={[shift]} fallback={error} />}
          </Box>
        )}
      </Stack>
      <ArchiveDialog projectId={projectId} opened={asking} shifts={[shift]} onClose={() => { onAsking(false); }} onConfirm={(requests) => { call(ARCHIVE_KEY, { ...requests[shift.id] }); }} />
    </Section>
  );
};
