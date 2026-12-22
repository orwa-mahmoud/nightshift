import { ACTION_KINDS } from "@contracts/catalog";
import { type NotArmed, SHIFT_PATHS, type ShiftActionReceipt, type WatchmanRequest } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useReason } from "@shared/api/reason";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

const WATCH_KEY = "shift.watch";

/** Arms the watchman of a running shift that has none, on the connection the shift was started on. */
const watchShift = (projectId: string, shiftId: string) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.watchman, { projectId, shiftId }), "POST", {} satisfies WatchmanRequest);

/** A running shift nothing watches: what that means, why when it is known, and the button that tries again. */
export const Unwatched = ({ projectId, shiftId, why = null, onWatched }: Readonly<{ projectId: string; shiftId: string; why?: NotArmed | null; onWatched?: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const reasonOf = useReason();
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  useAction(
    () => ({
      descriptor: {
        key: WATCH_KEY,
        kind: ACTION_KINDS.write,
        description: "Turn the watchman on for the open running shift that has none, so its agent is started again when its session ends before the work does.",
        on: { projectId, shiftId },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        const result = await watchShift(projectId, shiftId);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return result;
      },
    }),
    [projectId, shiftId, queryClient],
  );
  return (
    <Alert color="yellow" variant="light" title={t("watch.title")} data-testid="unwatched">
      <Stack gap="xs" align="flex-start">
        <Text size="sm">{t("watch.about")}</Text>
        {why !== null && error === null && (
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {t("watch.why", { reason: reasonOf(why.reason, why.words) })}
          </Text>
        )}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <Button size="xs" variant="light" color="yellow" loading={busy !== null} onClick={() => { call(WATCH_KEY, {}, onWatched); }}>
          {t("watch.retry")}
        </Button>
      </Stack>
    </Alert>
  );
};
