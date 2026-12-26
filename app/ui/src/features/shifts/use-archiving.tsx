import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ShiftActionReceipt, ShiftSummary } from "@contracts/shifts";
import { enumOf, projectIdField, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { isArchivable } from "@shared/shifts/standing";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useState } from "react";
import { useShifts } from "./api";
import { requestFields, requestsArgument } from "./archive-choices";
import { ArchiveDialog } from "./ArchiveDialog";
import { ArchiveDidNotWork, ArchiveStopped, type ArchiveStop, stopOf } from "./ArchiveDidNotWork";
import { archiveShifts, refreshAfterArchiving } from "./ArchiveShift";

/** The catalog action that archives shifts of the project, one or several. */
const ARCHIVE_MANY_KEY = "shifts.archive";

/** Archiving the `archivable` shifts of a page that lists them: its question, and what to show when it did not work. `settled` is called once a try ended, however it did. */
export const useArchiving = (projectId: string, archivable: readonly ShiftSummary[], settled: () => void) => {
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [stop, setStop] = useState<ArchiveStop | null>(null);
  /** The shifts the archive dialog asks about, kept while it closes so its words do not change under it. */
  const [asked, setAsked] = useState<readonly ShiftSummary[]>([]);
  const [asking, setAsking] = useState(false);
  /** The shifts the last archiving filed, by the ids they have in the Archive. */
  const [filed, setFiled] = useState<readonly string[]>([]);
  const addFiled = useCallback(({ shiftId }: ShiftActionReceipt) => { setFiled((now) => [...now, shiftId]); }, []);
  const ask = useCallback((some: readonly ShiftSummary[]) => { setAsked(some); setAsking(true); }, []);
  const archivableIds = archivable.map((shift) => shift.id);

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
        setStop(null);
        setFiled([]);
        return archiveShifts(projectId, wanted, requestsArgument(args.choices), addFiled)
          .catch((cause: unknown) => {
            setStop(stopOf(cause, wanted[0] ?? "", wanted, []));
            throw cause instanceof ArchiveStopped ? (cause.cause ?? cause) : cause;
          })
          .finally(() => {
            settled();
            refreshAfterArchiving(queryClient, projectId);
          });
      },
    }),
    [projectId, archivableIds.join("|"), archivable, queryClient],
  );

  const troubleOf = (message: string): ReactNode => (stop === null ? <StateView state={{ kind: "failed", message }} /> : <ArchiveDidNotWork projectId={projectId} stop={stop} shifts={asked} fallback={message} />);
  const trouble = error === null ? null : troubleOf(error);
  const dialog = (
    <ArchiveDialog projectId={projectId} opened={asking} shifts={asked} onClose={() => { setAsking(false); }} onConfirm={(requests) => { call(ARCHIVE_MANY_KEY, { projectId, shiftIds: asked.map((shift) => shift.id), choices: Object.entries(requests).map(([shiftId, request]) => ({ shiftId, ...request })) }); }} />
  );
  return { ask, asked, filed, busy: busy !== null, trouble, dialog };
};

const nothing = () => undefined;

/** Archiving for a page of another part of the app: it is told which shift can be archived, and asks about one. */
export const WithArchiving = ({ projectId, children }: Readonly<{
  projectId: string;
  children: (archiving: Readonly<{ can: (shiftId: string) => boolean; ask: (shiftId: string) => void }>) => ReactNode;
}>) => {
  const archivable = (useShifts(projectId).data?.shifts ?? []).filter(isArchivable);
  const { ask, trouble, dialog } = useArchiving(projectId, archivable, nothing);
  return (
    <>
      {trouble}
      {children({
        can: (shiftId) => archivable.some((shift) => shift.id === shiftId),
        ask: (shiftId) => { ask(archivable.filter((shift) => shift.id === shiftId)); },
      })}
      {dialog}
    </>
  );
};
