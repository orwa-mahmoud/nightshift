import { ACTION_KINDS } from "@contracts/catalog";
import { HEALTH_PATHS, type RepairResponse } from "@contracts/health";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { takeAnswer } from "../api/take-answer";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The verb of the fix that resets a shift, as Doctor offers it where nothing else sets its state right. */
export const RESET_VERB = "reset-shift";

/** The fix that resets the shift of this name, exactly as Doctor offers it. */
const resetOf = (shift: string): readonly string[] => [RESET_VERB, "--shift", shift];

/** Resets a shift whose runtime state is damaged, once the person says yes: it stops, its deadline goes, and its items and records stay. */
export const ResetShift = ({ projectId, shift }: Readonly<{ projectId: string; shift: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const key = `shift.reset.${shift}`;
  useAction(
    () => ({
      descriptor: {
        key,
        kind: ACTION_KINDS.destructive,
        description: `Reset the shift ${shift}, whose runtime state is damaged: it stops, and its deadline and temporary markers go. Its items, receipts and decisions stay, and Start goes on with it.`,
        on: { projectId, shiftId: shift },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        const answer = await sendJson<RepairResponse>(fillPath(HEALTH_PATHS.repairs, { projectId }), "POST", { fix: resetOf(shift) });
        takeAnswer(queryClient, QUERY_KEYS.projectHealth(projectId), answer.health);
        await Promise.all([QUERY_KEYS.shifts(projectId), QUERY_KEYS.health].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
        if (!answer.done) throw new Error(answer.said);
        return { reset: true };
      },
    }),
    [key, projectId, shift, queryClient],
  );
  return (
    <>
      <Button size="xs" color="red" variant="light" loading={busy !== null} style={{ alignSelf: "flex-start" }} onClick={() => { setAsking(true); }} data-testid="reset-shift">
        {t("reset.label")}
      </Button>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <ConfirmDialog opened={asking} title={t("reset.title")} body={t("reset.body")} action={t("reset.label")} onClose={() => { setAsking(false); }} onConfirm={() => { call(key, {}); }} />
    </>
  );
};
