import { ACTION_KINDS } from "@contracts/catalog";
import { MODEL_ROLES } from "@contracts/settings";
import { seatOf } from "@contracts/agents";
import type { ShiftDetail, ShiftPause } from "@contracts/shifts";
import { PAUSE_REASONS, SHIFT_ERROR_CODES } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Select, Stack, Text } from "@mantine/core";
import { NoAgentWords } from "@shared/agents/SeatFields";
import { type ModelChoice, useAgents, useModelChoices } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { PermissionsNote } from "@shared/settings/PermissionsNote";
import { withSaved } from "@shared/ui/choices";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconPlayerPause, IconPlayerPlay } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { resumeShift } from "./api";
import { LackingEvidence } from "./EvidenceMissing";
import { isPaused, isSetBack, isUnstarted, owesEvidence, standingKey } from "@shared/shifts/standing";

/** Since when a shift is paused and why, in one line for a list. */
export const PauseLine = ({ pause }: Readonly<{ pause: ShiftPause | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  if (pause === null) return null;
  return (
    <Text size="xs" c="dimmed" data-testid="pause-line">
      {t("pause.since", { when: format.dateTime(pause.from) })} {t(`pause.why.${pause.why}`)}
    </Text>
  );
};

/** The agent the shift's own list names, else the one that worked it, goes on with it. */
const SAME_AGENT = "";

/** The card is as wide as the page; the choice in it is not. */
const FIELD_WIDTH = 480;

/** Who goes on with a paused shift, or works one that never started. Its own Coordinator needs no agent from the list, so what the list cannot offer is only said. */
const AgentPick = ({ projectId, unstarted, choices, seat, onChange }: Readonly<{ projectId: string; unstarted: boolean; choices: readonly ModelChoice[]; seat: string; onChange: (seat: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const { overview, entries } = useAgents();
  const nameOf = useSeatName(projectId);
  const lines = withSaved(choices, [seat], (value) => {
    const named = seatOf(value);
    return named === null ? value : nameOf(named);
  });
  const unoffered = choices.length === 0 && <NoAgentWords reading={overview.isPending || entries.some(({ query }) => query.isPending)} unread={overview.isError} />;
  const says = unstarted ? unoffered : <>{t("pause.sameAgentHint")} {unoffered}</>;
  return (
    <Select
      size="xs"
      maw={FIELD_WIDTH}
      label={t(unstarted ? "pause.startAgent" : "pause.agent")}
      description={says}
      data={[{ value: SAME_AGENT, label: t(unstarted ? "pause.chosenAgent" : "pause.sameAgent") }, ...lines]}
      value={seat}
      onChange={(value) => { onChange(value ?? SAME_AGENT); }}
      allowDeselect={false}
      searchable
      nothingFoundMessage={tCommon("states.noMatch")}
    />
  );
};

/** A paused shift: since when and why, what stays as it is, and the button that goes on with it in place; one whose items are done and whose evidence is missing, which goes on the same way; or one that never started, and the button that starts it. Nothing for any other shift. */
export const PausedShift = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const queryClient = useQueryClient();
  const { call, busy, error, code } = useClick();
  const choices = useModelChoices({ connections: true, needs: "shift", role: MODEL_ROLES.coordinator, projectId });
  const [seat, setSeat] = useState(SAME_AGENT);
  const unstarted = isUnstarted(shift);
  const owes = owesEvidence(shift);
  const startable = isPaused(shift) || isSetBack(shift) || unstarted || owes;
  useAction(
    () => ({
      descriptor: {
        key: "shift.resume",
        kind: ACTION_KINDS.write,
        description: "Go on with the open shift where it stands, when it is paused or finished without all of its evidence, or start it when it never started: the same folder, worktrees, list and history. Left out, the agent its list names goes on with it, else the one that worked it.",
        on: { projectId, shiftId: shift.id },
        arguments: {
          type: "object",
          properties: {
            seat: { type: "string", enum: enumOf([SAME_AGENT, ...choices.map((choice) => choice.value)]), description: "`host` or `host model <id>` to go on with it on another agent." },
            trustFolder: { type: "boolean", description: "Only when the person said they trust the project's folder, after a resume answered folder-untrusted." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => startable,
      run: async (args, _signal, _onBehalf, byPerson) => {
        const named = typeof args.seat === "string" ? seatOf(args.seat) : null;
        const result = await resumeShift(projectId, shift.id, { ...named, ...(args.trustFolder === true ? { trustFolder: true } : {}) }, byPerson);
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return result;
      },
    }),
    [projectId, shift.id, startable, choices.map((choice) => choice.value).join("|")],
  );
  if (!startable) return null;
  const { pause } = shift;
  const resume = (trustFolder: boolean) => { call("shift.resume", { ...(seat === SAME_AGENT ? {} : { seat }), ...(trustFolder ? { trustFolder } : {}) }); };
  const untrusted = code === SHIFT_ERROR_CODES.folderUntrusted;
  return (
    <Section title={t(owes ? "evidenceMissing.title" : standingKey(shift))}>
      <Stack gap="sm" data-testid="paused-shift">
        {pause !== null && (
          <Stack gap={2}>
            <Text size="sm" fw={600}>
              <IconPlayerPause size={14} style={{ verticalAlign: "-2px", marginInlineEnd: 6 }} aria-hidden />
              {t("pause.since", { when: format.dateTime(pause.from) })} {t(`pause.why.${pause.why}`)}
            </Text>
            {pause.said !== null && (
              <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                <bdi>“{pause.said}”</bdi>
              </Text>
            )}
          </Stack>
        )}
        {owes ? (
          <LackingEvidence shift={shift} />
        ) : (
          <Text size="sm" c="dimmed">
            {unstarted ? t("pause.notStarted") : [t("pause.keeps"), ...(pause?.why === PAUSE_REASONS.deadline ? [t("pause.deadlineDropped")] : []), ...(pause?.why === PAUSE_REASONS.budget ? [t("pause.raiseBudget")] : [])].join(" ")}
          </Text>
        )}
        <AgentPick projectId={projectId} unstarted={unstarted} choices={choices} seat={seat} onChange={setSeat} />
        <PermissionsNote projectId={projectId} place={{ kind: "shift", shiftId: shift.id }} />
        <Button w={{ base: "100%", sm: "fit-content" }} leftSection={<IconPlayerPlay size={16} />} loading={busy !== null} onClick={() => { resume(false); }}>
          {t(unstarted ? "pause.start" : "pause.resume")}
        </Button>
        {untrusted && (
          <Alert color="yellow" variant="light" title={tPlans("start.trustTitle")}>
            <Stack gap="xs" align="flex-start">
              <Text size="sm">{tPlans("start.trust")}</Text>
              <Button size="xs" variant="light" color="yellow" loading={busy !== null} onClick={() => { resume(true); }}>
                {unstarted ? tPlans("start.trustAndStart") : t("pause.trustAndResume")}
              </Button>
            </Stack>
          </Alert>
        )}
        {error !== null && !untrusted && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Section>
  );
};
