import type { AgentSeat, Seat, SeatRole } from "@contracts/plans";
import { SEAT_ROLES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, SimpleGrid, Skeleton, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useClick } from "@shared/catalog/use-click";
import { withSaved } from "@shared/ui/choices";
import { QueryState } from "@shared/ui/QueryState";
import { Saved } from "@shared/ui/Saved";
import { StateView } from "@shared/ui/StateView";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, seatOfChoice, useWorkers } from "./api";
import { EffortField, SeatSelect, useKeptEffort } from "./assignments/SeatPick";

const ROLES = Object.values(SEAT_ROLES);
const COLUMNS = { base: 1, sm: ROLES.length };

/** A default as the project keeps it, with an empty part for one it does not say; null for one that names no agent. */
const seatKept = ({ host, model, effort }: AgentSeat): Seat | null => (host === "" ? null : { host, ...(model === "" ? {} : { model }), ...(effort === "" ? {} : { effort }) });

const sameSeat = (left: Seat | null, right: Seat | null): boolean => left?.host === right?.host && left?.model === right?.model && left?.effort === right?.effort;

/** Who does a role's work while the project names nobody for it. */
const useUnsetWords = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (role: SeatRole): string => t(role === SEAT_ROLES.coordinator ? "agents.startersChoice" : "agents.coordinatorsChoice");
};

/** One role's agent, model and effort, saved together; with no agent the role has no default. */
const RoleDefault = ({ projectId, role, saved, choices }: Readonly<{ projectId: string; role: SeatRole; saved: Seat | null; choices: readonly ModelChoice[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const nameOf = useSeatName(projectId);
  const unsetWords = useUnsetWords();
  const keepEffort = useKeptEffort();
  const { call, busy, error, done } = useClick();
  /** What the person picked since; undefined while they left the default as it is. */
  const [picked, setPicked] = useState<Seat | null>();
  const seat = picked === undefined ? saved : picked;
  const isUnchanged = sameSeat(seat, saved);
  const name = t(`defaults.${role}`);
  const clearButtonProps = useClearButton({ label: name });
  return (
    <Stack gap="xs" role="group" aria-label={name}>
      <SeatSelect
        size="xs"
        label={name}
        placeholder={unsetWords(role)}
        choices={choices}
        lines={withSaved(choices, [choiceOfSeat(saved)], (value) => nameOf(seatOfChoice(value)))}
        value={choiceOfSeat(seat)}
        onChange={(value) => { setPicked(value === null ? null : keepEffort(seat, seatOfChoice(value))); }}
        clearable
        clearButtonProps={clearButtonProps}
        disabled={busy !== null}
      />
      {seat !== null && (
        <EffortField size="xs" label={t("agents.fields.effort")} aria-label={t("agents.fields.effortOf", { name })} seat={seat} onChange={(effort) => { setPicked({ ...seatOfChoice(choiceOfSeat(seat) ?? ""), ...(effort === null ? {} : { effort }) }); }} disabled={busy !== null} />
      )}
      <ModelFlag seat={seat} />
      <Group gap="xs">
        <Button size="xs" variant="light" loading={busy !== null} disabled={isUnchanged} onClick={() => { call("agents.set", { role, seat: choiceOfSeat(seat) ?? "", effort: seat?.effort ?? "" }, () => { setPicked(undefined); }); }}>
          {tCommon("actions.save")}
        </Button>
        <Saved shown={done && isUnchanged} />
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

/** Who works for the project where a plan names nobody: said in one line, with the fields that change it on demand. */
export const ProjectDefaults = ({ projectId, choices }: Readonly<{ projectId: string; choices: Readonly<Record<SeatRole, readonly ModelChoice[]>> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const nameOf = useSeatName(projectId);
  const workers = useWorkers(projectId);
  const [changing, setChanging] = useState(false);
  const agents = workers.data?.agents;
  const unsetWords = useUnsetWords();
  const nameOfDefault = (role: SeatRole, seat: Seat | null) => (seat === null ? unsetWords(role) : nameOf(seat));
  const skeleton = (
    <SimpleGrid cols={COLUMNS} aria-busy="true">
      {ROLES.map((role) => (
        <Skeleton key={role} height={88} radius="md" />
      ))}
    </SimpleGrid>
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
                {nameOfDefault(role, seatKept(agents[role]))}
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
          <SimpleGrid cols={COLUMNS}>
            {ROLES.map((role) => (
              <RoleDefault key={role} projectId={projectId} role={role} saved={seatKept(agents[role])} choices={choices[role]} />
            ))}
          </SimpleGrid>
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
