import type { Seat, SeatRole } from "@contracts/plans";
import { SEAT_ROLES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Skeleton, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useClick } from "@shared/catalog/use-click";
import { QueryState } from "@shared/ui/QueryState";
import { Saved } from "@shared/ui/Saved";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, seatOfChoice, useWorkers } from "./api";

type Choices = { value: string; label: string }[];

const ROLES = Object.values(SEAT_ROLES);

const RoleDefault = ({ role, seat, choices }: Readonly<{ role: SeatRole; seat: Seat; choices: { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const [value, setValue] = useState<string | null>(choiceOfSeat(seat));
  return (
    <Stack gap={4}>
      <Group align="flex-end" gap="xs">
        <Select label={t(`defaults.${role}`)} placeholder={t("defaults.notSet")} data={choices} value={value} onChange={setValue} searchable style={{ flex: 1 }} />
        <Button size="xs" variant="light" disabled={value === null} onClick={() => { if (value !== null) call("agents.set", { role, seat: value }); }}>
          {tCommon("actions.save")}
        </Button>
      </Group>
      {value !== null && <ModelFlag seat={seatOfChoice(value)} />}
      <Saved shown={done} />
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

/** Who works for the project where a plan names nobody: said in one line, with the fields that change it on demand. */
export const ProjectDefaults = ({ projectId, choices }: Readonly<{ projectId: string; choices: Readonly<Record<SeatRole, Choices>> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const nameOf = useSeatName(projectId);
  const workers = useWorkers(projectId);
  const [changing, setChanging] = useState(false);
  const agents = workers.data?.agents;
  const nameOfDefault = ({ host, model, effort }: Seat) => (host === "" ? t("defaults.notSet") : nameOf({ host, ...(model === "" ? {} : { model }), ...(effort === "" ? {} : { effort }) }));
  const skeleton = (
    <Group grow align="flex-start" aria-busy="true">
      {ROLES.map((role) => (
        <Skeleton key={role} height={88} radius="md" />
      ))}
    </Group>
  );
  return (
    <QueryState isPending={workers.isPending} error={workers.error} hasData={agents !== undefined} onRetry={() => void workers.refetch()} skeleton={skeleton}>
      {agents !== undefined && !changing && (
        <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
          <Group gap="lg" data-testid="project-defaults">
            {ROLES.map((role) => (
              <Text key={role} size="xs">
                <Text span size="xs" c="dimmed">
                  {t(`defaults.${role}`)}:
                </Text>{" "}
                {nameOfDefault(agents[role])}
              </Text>
            ))}
          </Group>
          <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} onClick={() => { setChanging(true); }}>
            {t("changeRoles")}
          </Button>
        </Group>
      )}
      {agents !== undefined && changing && (
        <Stack gap="xs">
          <Group grow align="flex-start">
            {ROLES.map((role) => (
              <RoleDefault key={role} role={role} seat={agents[role]} choices={choices[role]} />
            ))}
          </Group>
          <Group justify="flex-end">
            <Button size="xs" variant="default" onClick={() => { setChanging(false); }}>
              {tCommon("actions.close")}
            </Button>
          </Group>
        </Stack>
      )}
    </QueryState>
  );
};
