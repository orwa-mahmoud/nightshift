import { AGENT_ROLES, SHIFT_PATHS, type ShiftDetail } from "@contracts/shifts";
import { TIMELINE_PATH, type TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { atWork } from "@features/shifts/at-work";
import { useWorkerName } from "@features/shifts/floor/FloorGlance";
import { Text } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { parseInline, plainText } from "@shared/markdown/parse";
import { useTranslation } from "react-i18next";
import classes from "./approval.module.css";

/** What a call on a shift is about: the shift, or the one agent of it that is named, and everyone at work on it. */
export interface Target {
  readonly shift: ShiftDetail;
  readonly agent: ShiftDetail | null;
  readonly working: ReturnType<typeof atWork>["agents"];
}

/** The actions that stop what they name, whose question says who stops with it. */
export const STOPS: ReadonlySet<string> = new Set(["shift.stop", "assistant.shift.stop"]);

export const readTarget = async (projectId: string, shiftId: string): Promise<Target> => {
  const read = (id: string) => getJson<ShiftDetail>(fillPath(SHIFT_PATHS.shift, { projectId, shiftId: id }));
  const named = await read(shiftId);
  const shift = named.parentId === null ? named : await read(named.parentId);
  const timeline = await getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId: shift.id }));
  return { shift, agent: named.role === AGENT_ROLES.coordinator ? null : named, working: atWork(shift, shift.items, timeline).agents };
};

const plain = (title: string): string => plainText(parseInline(title));

/** Exactly what a call on a shift acts on and, when it stops something, whether anybody else stops with it. */
export const ShiftTarget = ({ target, stops }: Readonly<{ target: Target; stops: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const { shift, agent, working } = target;
  const numberOf = (itemId: string | null) => shift.items.find((item) => item.id === itemId)?.number;
  const title = plain(shift.title);
  const names = working.map((worker) => {
    const number = numberOf(worker.itemId);
    return number === undefined ? workerName(worker) : tShifts("floor.onItem", { who: workerName(worker), number });
  });
  return (
    <>
      <Text className={classes.record} data-testid="approval-record">
        <bdi>{agent === null ? title : t("target.agent", { who: workerName(agent), number: numberOf(agent.itemId) ?? agent.itemId ?? "", title })}</bdi>
      </Text>
      {stops && (agent !== null || names.length > 0) && (
        <Text size="sm" data-testid="approval-reach">
          {agent === null ? t("target.agents", { count: names.length, names: names.join(", ") }) : t("target.only")}
        </Text>
      )}
    </>
  );
};
