import { AGENT_ROLES, SHIFT_PATHS, type ShiftDetail } from "@contracts/shifts";
import { TIMELINE_PATH, type TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { type AtWork, atWork, headcount } from "@features/shifts/at-work";
import { useWorkerName } from "@features/shifts/floor/FloorGlance";
import { Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import classes from "@shared/approval/approval.module.css";
import type { ShiftTargetProps } from "@shared/approval/shift-target";
import { parseInline, plainText } from "@shared/markdown/parse";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/** The shift a call is about, or the one agent of it that is named, and everyone at work on it. */
interface Target {
  readonly shift: ShiftDetail;
  readonly agent: ShiftDetail | null;
  readonly working: AtWork;
}

/** The actions that stop what they name, whose question says who stops with it. */
const STOPS: ReadonlySet<string> = new Set(["shift.stop", "assistant.shift.stop"]);

const readTarget = async (projectId: string, shiftId: string): Promise<Target> => {
  const read = (id: string) => getJson<ShiftDetail>(fillPath(SHIFT_PATHS.shift, { projectId, shiftId: id }));
  const named = await read(shiftId);
  const shift = named.parentId === null ? named : await read(named.parentId);
  const timeline = await getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId: shift.id }));
  return { shift, agent: named.role === AGENT_ROLES.coordinator ? null : named, working: atWork(shift, shift.items, timeline) };
};

const plain = (title: string): string => plainText(parseInline(title));

/** Exactly what a call on a shift acts on and, when it stops something, whether anybody else stops with it. */
export const ShiftTarget = ({ projectId, shiftId, action, does }: Readonly<ShiftTargetProps>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
  const { data, isError } = useQuery({ queryKey: ["approval-target", projectId, shiftId], queryFn: () => readTarget(projectId, shiftId) });
  const stops = STOPS.has(action);
  if (data === undefined) {
    return (
      <>
        <Text fw={600}>{does}</Text>
        {isError && <Text className={classes.record}><bdi>{shiftId}</bdi></Text>}
      </>
    );
  }
  const { shift, agent, working } = data;
  const numberOf = (itemId: string | null) => shift.items.find((item) => item.id === itemId)?.number;
  const title = plain(shift.title);
  const named = working.agents.map((worker) => {
    const number = numberOf(worker.itemId);
    return number === undefined ? workerName(worker) : tShifts("floor.onItem", { who: workerName(worker), number });
  });
  const names = working.subagents === 0 ? named : [...named, tShifts("atWork.subagents", { count: working.subagents })];
  return (
    <>
      <Text fw={600}>{stops && agent !== null ? t("does.stopAgent") : does}</Text>
      <Text className={classes.record} data-testid="approval-record">
        <bdi>{agent === null ? title : t("target.agent", { who: workerName(agent), number: numberOf(agent.itemId) ?? agent.itemId ?? "", title })}</bdi>
      </Text>
      {stops && (agent !== null || names.length > 0) && (
        <Text size="sm" data-testid="approval-reach">
          {agent === null ? t("target.agents", { count: headcount(working), names: format.names(names) }) : t("target.only")}
        </Text>
      )}
    </>
  );
};
