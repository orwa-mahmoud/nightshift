import type { ShiftDetail } from "@contracts/shifts";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, TextInput } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { parseInline, plainText } from "@shared/markdown/parse";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAgentPlace } from "./agent-place";
import { useRoleCounts } from "./AgentsAtWork";
import { type AtWork, headcount } from "./at-work";
import { isUnended } from "@shared/shifts/standing";

/** The catalog action that stops the shift whose page is open. */
export const STOP_KEY = "shift.stop";

/** What the stop button asks before it stops: exactly what stops, and everyone who stops with it. */
const useStopWords = (projectId: string, shift: ShiftDetail, work: AtWork) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { who } = useAgentPlace(projectId, shift);
  const counts = useRoleCounts();
  if (shift.role !== AGENT_ROLES.coordinator) return { label: t("actions.stopAgent"), title: t("actions.stopAgentTitle", { who }), body: t("actions.stopAgentBody") };
  const others = headcount(work) === 0 ? [] : [t("actions.stopsWith", { agents: counts(work) })];
  return { label: t("actions.stop"), title: t("actions.stopTitle", { title: plainText(parseInline(shift.title)) }), body: [t(isUnended(shift) ? "actions.stopClosedBody" : "actions.stopBody"), ...others].join(" ") };
};

/** The button that stops a shift, or one of its agents, and asks first; why it did not stop is said under it. */
export const StopShift = ({ projectId, shift, work }: Readonly<{ projectId: string; shift: ShiftDetail; /** Who works on it at this moment. */ work: AtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { body, ...words } = useStopWords(projectId, shift, work);
  const { call, busy, error } = useClick();
  const [reason, setReason] = useState("");
  return (
    <>
      <ConfirmButton
        size="xs"
        variant="light"
        loading={busy !== null}
        {...words}
        body={
          <Stack gap="sm">
            {body}
            <TextInput label={t("actions.stopReason")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} dir="auto" />
          </Stack>
        }
        onConfirm={() => { call(STOP_KEY, { reason }, () => { setReason(""); }); }}
      />
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </>
  );
};
