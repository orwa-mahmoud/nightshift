import { SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Text } from "@mantine/core";
import { GONE, STANDING_COLOURS } from "@shared/shifts/standing";
import { useTranslation } from "react-i18next";
import type { FloorState } from "./replay";

interface FloorStatusProps extends Pick<FloorState, "paused" | "pause" | "ended"> {
  /** The shift runs and its own agent is gone. */
  readonly deserted: boolean;
  /** The shift is over and nobody clocked it out. */
  readonly finished: boolean;
}

/** Whether the shift stands paused or ended at the moment shown; nothing while it is under way. */
export const FloorStatus = ({ paused, pause, ended, deserted, finished }: Readonly<FloorStatusProps>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (!paused && pause === null && !ended && !deserted) return null;
  return (
    <Group gap="xs" wrap="nowrap">
      {deserted && <Badge color={STANDING_COLOURS[GONE]}>{t(`state.${GONE}`)}</Badge>}
      {paused && <Badge color="gray">{t("floor.paused")}</Badge>}
      {pause !== null && <Badge color="gray">{t("floor.steps.paused")}</Badge>}
      {ended && pause === null && <Badge color="teal">{t(finished ? `state.${SHIFT_STATES.ended}` : "floor.ended")}</Badge>}
    </Group>
  );
};

/** Why the shift is paused at the moment shown, with what its owner said. */
export const PauseNote = ({ pause }: Readonly<Pick<FloorState, "pause">>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (pause === null) return null;
  return (
    <Text size="xs" data-testid="floor-pause">
      <Text span inherit fw={600}>
        {t("floor.steps.paused")}
      </Text>{" "}
      {t(`pause.why.${pause.why}`)}
      {pause.said !== null && pause.said !== "" && ` “${pause.said}”`}
    </Text>
  );
};
