import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useRunning } from "@shared/worktrees/running";
import { RunningPrograms } from "@shared/worktrees/RunningPrograms";
import { useTranslation } from "react-i18next";

/** What runs from the worktrees of a shift that is not archived. Nothing when nothing does. */
export const RunningNow = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { data, error } = useRunning(projectId);
  const running = (data?.running ?? []).filter(({ shiftId }) => shiftId === shift.id);
  if (running.length === 0 && error === null) return null;
  return (
    <Section title={t("running.title")}>
      {running.length === 0 ? <StateView state={{ kind: "failed", message: t("running.unread") }} /> : <RunningPrograms projectId={projectId} running={running} asksFirst={shift.state === SHIFT_STATES.armed} />}
    </Section>
  );
};
