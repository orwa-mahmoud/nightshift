import { SHIFT_ERROR_CODES, type ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder } from "@core/direction";
import { Alert, Stack, Text } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { plainWords } from "@shared/markdown/parse";
import { useTranslation } from "react-i18next";
import { AskAgentToFix, CommandDetails } from "@shared/chat/AskAgentToFix";
import { ReportProblem } from "@shared/chat/ReportProblem";

/** How an archive from the app ended when it did not file every shift it was given. */
export interface ArchiveStop {
  readonly shiftId: string;
  readonly said: string;
  readonly left: readonly string[];
  readonly filed: readonly string[];
  /** The program that kept a file open; empty when it is not known; null when none did. */
  readonly heldBy: string | null;
  /** The program that was to be shut down first and still runs; null when none does. */
  readonly stillRuns: string | null;
}

/** An archive that stopped, carrying what the page and the conversation need. */
export class ArchiveStopped extends Error {
  readonly stop: ArchiveStop;
  constructor(stop: ArchiveStop, cause: unknown) {
    super(cause instanceof Error ? cause.message : String(cause), { cause });
    this.name = "ArchiveStopped";
    this.stop = stop;
  }
}

const saidOf = (cause: unknown): string => {
  if (cause instanceof ApiError) return cause.detail ?? cause.message;
  return cause instanceof Error ? cause.message : String(cause);
};

/** The program a refusal with the code `about` names; null for any other refusal. */
const programOf = (cause: unknown, about: string): string | null => {
  if (!(cause instanceof ApiError)) return null;
  const code: string = cause.code;
  return code === about ? (cause.detail ?? "") : null;
};

/** What to keep of a filing that threw, for the shift it stopped on and those not yet tried. */
export const stopOf = (cause: unknown, shiftId: string, left: readonly string[], filed: readonly string[]): ArchiveStop => {
  if (cause instanceof ArchiveStopped) return cause.stop;
  return { shiftId, said: saidOf(cause), left, filed, heldBy: programOf(cause, SHIFT_ERROR_CODES.fileOpen), stillRuns: programOf(cause, SHIFT_ERROR_CODES.programStays) };
};

const titleOf = (shifts: readonly ShiftSummary[], id: string): string => {
  const title = shifts.find((shift) => shift.id === id)?.title ?? "";
  return title === "" ? id : plainWords(title);
};

/** The refusal, the command's lines, what is still in its old place, and the button that gives it to an agent. */
export const ArchiveDidNotWork = ({ projectId, stop, shifts, fallback }: Readonly<{ projectId: string; stop: ArchiveStop; shifts: readonly ShiftSummary[]; fallback: string }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const names = (ids: readonly string[]) => ids.map((id) => titleOf(shifts, id)).join(", ");
  const holder = stop.heldBy === "" ? tCommon("errors.shift-file-open") : tCommon("fileOpenIn", { program: stop.heldBy });
  const held = stop.heldBy === null ? null : holder;
  const message = t("archiving.askMessage", {
    shift: names([stop.shiftId]),
    command: `ns archive-receipts --shift ${stop.shiftId}`,
    said: stop.said === "" ? fallback : stop.said,
    left: names(stop.left),
  });
  const english = i18n.getFixedT("en", NAMESPACES.shifts);
  const said = stop.said === "" || stop.said === fallback ? english("archiving.reportFailed") : stop.said;
  // Nothing went wrong that an agent could repair: the person shuts the program down, or keeps the folder.
  const repairable = stop.stillRuns === null;
  return (
    <Alert color="red" variant="light" role="alert" data-testid="archive-did-not-work">
      <Stack gap="xs">
        <Text size="sm">{stop.stillRuns === null ? (held ?? fallback) : tCommon("programStays", { program: inOwnOrder(stop.stillRuns) })}</Text>
        {stop.filed.length > 0 && <Text size="sm">{t("archiving.partWay", { filed: names(stop.filed) })}</Text>}
        {stop.left.length > 0 && <Text size="sm">{t("archiving.stillThere", { left: names(stop.left) })}</Text>}
        {repairable && stop.said !== fallback && <CommandDetails said={stop.said} startsOpen />}
        {repairable && <AskAgentToFix
          projectId={projectId}
          message={message}
          beside={(
            <ReportProblem
              projectId={projectId}
              happened={english("archiving.reportHappened", { shift: names([stop.shiftId]) })}
              steps={english("archiving.reportSteps", { command: `ns archive-receipts --shift ${stop.shiftId}`, left: names(stop.left) })}
              error={said}
            />
          )}
        />}
      </Stack>
    </Alert>
  );
};
