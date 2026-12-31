import { ACTION_KINDS } from "@contracts/catalog";
import type { ShiftDetail, StillAtWork } from "@contracts/shifts";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Code, Group, Stack, Text } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { useNow } from "@shared/hooks/use-now";
import { isStopping, standingKey } from "@shared/shifts/standing";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { withKeys } from "@shared/ui/keys";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { useAgentPlace } from "./agent-place";
import { stopShift } from "./api";
import { useWorkerName } from "./floor/FloorGlance";

const STOP_NOW_KEY = "shift.stopNow";

const CommandText = ({ command }: Readonly<{ command: string }>) => (
  <Code block dir="ltr" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
    {command}
  </Code>
);

/** One that still works on it: who it is, and the command it waits for, with the time that has run. */
const Waiting = ({ projectId, shift, one }: Readonly<{ projectId: string; shift: ShiftDetail; one: StillAtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const workerName = useWorkerName();
  const format = useFormat();
  const now = useNow(one.since !== null);
  const agent = shift.agents.find(({ id }) => id === one.agentId);
  const { who: agentWho } = useAgentPlace(projectId, agent ?? shift);
  const isCoordinator = agent === undefined && shift.role === AGENT_ROLES.coordinator;
  const worker = isCoordinator ? workerName(shift) : agentWho;
  const who = one.conversation === null ? worker : t("stopping.conversation", { host: hostName(one.conversation) });
  const ran = one.since === null ? null : Math.max(0, Math.floor((now - Date.parse(one.since)) / SECOND_MS));
  return (
    <Stack gap={4} data-testid="still-at-work">
      <Text size="sm">{one.command === null ? t("stopping.turn", { who }) : t("stopping.command", { who, time: format.duration(ran) })}</Text>
      {one.command !== null && <CommandText command={one.command} />}
      {one.conversation !== null && <Text size="sm" fw={600}>{t("stopping.theirs")}</Text>}
    </Stack>
  );
};

/** A shift, or one of its agents, that was told to stop while somebody still works on it: whom and what it waits for, and the button that ends the agents Nightshift started without waiting. Nothing for any other. */
export const StoppingShift = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const staying = shift.stopping ?? [];
  const started = staying.filter((one) => one.conversation === null);
  const endable = started.length > 0;
  useAction(
    () => ({
      descriptor: {
        key: STOP_NOW_KEY,
        kind: ACTION_KINDS.destructive,
        description: "End the agents Nightshift started for the open shift at once, while it is stopping. The command each runs is cut off and may be left half done. A conversation the person opened goes on.",
        on: { projectId, shiftId: shift.id },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => endable,
      run: async () => {
        const result = await stopShift(projectId, shift.id, { now: true });
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return result;
      },
    }),
    [projectId, shift.id, endable],
  );
  if (!isStopping(shift)) return null;
  const cutOff = started.flatMap(({ command }) => (command === null ? [] : [command]));
  return (
    <Section title={t(standingKey(shift))}>
      <Stack gap="sm" data-testid="stopping-shift">
        <Text size="sm" c="dimmed">{t(shift.role === AGENT_ROLES.coordinator ? "stopping.lead" : "stopping.leadAgent")}</Text>
        {endable && (
          <Group>
            <ConfirmButton
              size="xs"
              variant="light"
              loading={busy !== null}
              label={t("stopping.now")}
              title={t("stopping.nowTitle")}
              body={
                <Stack gap="xs">
                  {t(cutOff.length > 0 ? "stopping.cutsOff" : "stopping.nowIdle")}
                  {withKeys(cutOff, (command) => command).map(({ key, item }) => <CommandText key={key} command={item} />)}
                </Stack>
              }
              onConfirm={() => { call(STOP_NOW_KEY, {}); }}
            />
          </Group>
        )}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {withKeys(staying, (one) => one.agentId ?? "").map(({ key, item }) => <Waiting key={key} projectId={projectId} shift={shift} one={item} />)}
      </Stack>
    </Section>
  );
};
