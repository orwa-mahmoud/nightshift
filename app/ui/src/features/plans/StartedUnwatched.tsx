import type { NotArmed } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { Unwatched } from "@shared/shifts/Unwatched";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useTranslation } from "react-i18next";

/** A shift a start started while its watchman could not be armed. */
export interface UnwatchedStart {
  readonly shiftId: string;
  readonly why: NotArmed;
}

/** What the Start window says once the shift started without its watchman: that it runs, that nothing watches it, and the way to try again. */
export const StartedUnwatched = ({ projectId, started, onDone }: Readonly<{ projectId: string; started: UnwatchedStart; /** The person is through with the window, or the shift is watched now. */ onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  return (
    <Dialog opened onClose={onDone} title={t("start.label")} radius="lg">
      <Stack gap="sm" data-testid="started-unwatched">
        <Text size="sm">{tShifts("watch.started")}</Text>
        <Unwatched projectId={projectId} shiftId={started.shiftId} why={started.why} onWatched={onDone} />
        <DialogFooter>
          <Button variant="default" onClick={onDone}>
            {tShifts("watch.openShift")}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
