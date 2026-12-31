import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ArchiveRequest, ShiftActionReceipt, ShiftSummary } from "@contracts/shifts";
import { enumOf, projectIdField, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClicksOn } from "@shared/catalog/use-clicks-on";
import { isArchivable } from "@shared/shifts/standing";
import { NAMESPACES } from "@core/constants";
import { Box, Text } from "@mantine/core";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useState } from "react";
import { useShifts } from "./api";
import { requestFields, requestsArgument } from "./archive-choices";
import { ArchiveDialog } from "./ArchiveDialog";
import { ArchiveDidNotWork, ArchiveStopped, type ArchiveStop, stopOf } from "./ArchiveDidNotWork";
import { archiveShifts, refreshAfterArchiving } from "./ArchiveShift";

/** The catalog action that archives shifts of the project, one or several. */
const ARCHIVE_MANY_KEY = "shifts.archive";

/** How the archiving of one shift stands: whether it goes on or waits for another, and why it did not work. */
export interface ArchivingState {
  readonly busy: boolean;
  /** Whether it waits for another shift of the project to be archived first. */
  readonly waits: boolean;
  /** Why it did not work; null when nothing went wrong. */
  readonly trouble: ReactNode;
}

/**
 * Archiving the `archivable` shifts of a page that lists them: its question, and how each shift asked
 * about stands. The shifts of a project are filed one after another, however they were asked for, and
 * each keeps its own progress and its own refusal. `settled` hears of each one whose try ended.
 */
export const useArchiving = (projectId: string, archivable: readonly ShiftSummary[], settled: (shiftId: string) => void) => {
  const queryClient = useQueryClient();
  const { click, of } = useClicksOn(`archive:${projectId}`, `archive:${projectId}`);
  /** How the last try of each shift stopped, by its id. */
  const [stops, setStops] = useState<Readonly<Record<string, ArchiveStop>>>({});
  /** The shifts the archive dialog asks about, kept while it closes so its words do not change under it. */
  const [asked, setAsked] = useState<readonly ShiftSummary[]>([]);
  const [asking, setAsking] = useState(false);
  /** The shifts filed from here, by the ids they have in the Archive. */
  const [filed, setFiled] = useState<readonly string[]>([]);
  const addFiled = useCallback(({ shiftId }: ShiftActionReceipt) => { setFiled((now) => [...now, shiftId]); }, []);
  const ask = useCallback((some: readonly ShiftSummary[]) => { setAsked(some); setAsking(true); }, []);
  const archivableIds = archivable.map((shift) => shift.id);

  /** Keeps why the archiving of one of `wanted` stopped, for its card, and says it to whoever asked. */
  const stopped = (cause: unknown, wanted: readonly string[]): never => {
    const stop = stopOf(cause, wanted[0] ?? "", wanted, []);
    setStops((now) => ({ ...now, [stop.shiftId]: stop }));
    throw cause instanceof ArchiveStopped ? (cause.cause ?? cause) : cause;
  };
  useAction(
    () => ({
      descriptor: {
        key: ARCHIVE_MANY_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Archive shifts of the project that are finished or paused, one or several: each unfinished item becomes a draft or is closed as already done or not needed, each open decision is kept open in the project or answered first, open findings go to the project, and each folder moves to the Archive. A paused shift cannot be resumed afterwards. A shift does not move while an item or decision of it has no choice: ask the person about each. A shift at work is stopped first.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            shiftIds: { type: "array", items: { type: "string", enum: enumOf(archivableIds) }, minItems: 1, uniqueItems: true, description: "The shifts to archive." },
            choices: {
              type: "array",
              items: {
                type: "object",
                properties: { shiftId: { type: "string", enum: enumOf(archivableIds) }, ...requestFields(archivable) },
                required: ["shiftId"],
                additionalProperties: false,
              },
              description: "What was chosen about the open work of each shift; one that leaves no item or decision open needs none.",
            },
          },
          required: ["projectId", "shiftIds"],
          additionalProperties: false,
        },
      },
      isAvailable: () => archivableIds.length > 0,
      run: (args) => {
        const wanted = textListArgument(args.shiftIds, "shiftIds");
        const other = wanted.filter((id) => !archivableIds.includes(id));
        const not = other.length === 0 ? "" : `, not ${other.join(", ")}`;
        if (wanted.length === 0 || not !== "") throw new Error(`shiftIds must name finished or paused shifts of the project ${projectId}${not}`);
        // What was archived before a refusal stays archived, so every list is read again either way.
        return archiveShifts(projectId, wanted, requestsArgument(args.choices), addFiled)
          .catch((cause: unknown) => stopped(cause, wanted))
          .finally(() => {
            for (const id of wanted) settled(id);
            refreshAfterArchiving(queryClient, projectId);
          });
      },
    }),
    [projectId, archivableIds.join("|"), archivable, queryClient],
  );

  /** How the archiving of `shift` stands. One that was filed stays busy until it has left the list. */
  const stateOf = useCallback(
    (shift: ShiftSummary): ArchivingState => {
      const { busy, waits, error, done } = of(shift.id);
      const stop = stops[shift.id];
      const why = (message: string): ReactNode => (stop === undefined ? <StateView state={{ kind: "failed", message }} /> : <ArchiveDidNotWork projectId={projectId} stop={stop} shifts={[shift]} fallback={message} />);
      return { busy: busy !== null || done !== null, waits, trouble: error === null ? null : why(error) };
    },
    [of, stops, projectId],
  );
  const confirm = (requests: Readonly<Record<string, ArchiveRequest>>) => {
    for (const { id } of asked) void click(id, ARCHIVE_MANY_KEY, { projectId, shiftIds: [id], choices: requests[id] === undefined ? [] : [{ shiftId: id, ...requests[id] }] });
  };
  const dialog = <ArchiveDialog projectId={projectId} opened={asking} shifts={asked} onClose={() => { setAsking(false); }} onConfirm={confirm} />;
  return { ask, filed, stateOf, dialog };
};

/** What a shift's card says of its own archiving: that it goes on or waits, and why it did not work. A press on it is not one on the card. */
export const ArchivingLine = ({ state: { busy, waits, trouble } }: Readonly<{ state: ArchivingState }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (!busy && trouble === null) return null;
  return (
    <Box onClick={(event) => { event.stopPropagation(); }} data-testid="archiving-line">
      {busy && <Text size="xs" c="dimmed" role="status">{t(waits ? "archiving.waits" : "archiving.now")}</Text>}
      {trouble}
    </Box>
  );
};

const nothing = () => undefined;

/** Archiving for a page of another part of the app: it is told which shift can be archived, and asks about one. */
export const WithArchiving = ({ projectId, children }: Readonly<{
  projectId: string;
  children: (archiving: Readonly<{ can: (shiftId: string) => boolean; ask: (shiftId: string) => void; lineOf: (shiftId: string) => ReactNode }>) => ReactNode;
}>) => {
  const archivable = (useShifts(projectId).data?.shifts ?? []).filter(isArchivable);
  const { ask, stateOf, dialog } = useArchiving(projectId, archivable, nothing);
  return (
    <>
      {children({
        can: (shiftId) => archivable.some((shift) => shift.id === shiftId),
        ask: (shiftId) => { ask(archivable.filter((shift) => shift.id === shiftId)); },
        lineOf: (shiftId) => archivable.filter((shift) => shift.id === shiftId).map((shift) => <ArchivingLine key={shift.id} state={stateOf(shift)} />),
      })}
      {dialog}
    </>
  );
};
