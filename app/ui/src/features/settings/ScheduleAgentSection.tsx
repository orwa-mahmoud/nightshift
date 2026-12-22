import { AGENT_PATHS, type AgentsOverview, seatOf, seatText } from "@contracts/agents";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Select, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useAgentsOverview, useModelChoices } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { AGENT_FLAGS, useSeatOffer } from "@shared/agents/use-seat-offer";
import { sendJson } from "@shared/api/client";
import { withSaved } from "@shared/ui/choices";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { SaveProblem } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

/** The choice that names no agent: the first installed one that can do what the schedule asks. */
const FIRST_ABLE = "first-able";

/** What a schedule that names no agent runs on. */
export const ScheduleAgentSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const queryClient = useQueryClient();
  const overview = useAgentsOverview();
  const seatName = useSeatName();
  const chosen = overview.data?.scheduleDefault ?? null;
  const choices = useModelChoices({ connections: true, role: MODEL_ROLES.coordinator, keep: [chosen] });
  const seat = seatOf(chosen ?? "");
  const offer = useSeatOffer({ host: seat === null ? "" : seatText({ host: seat.host, connection: seat.connection ?? "" }), model: seat?.model ?? "", effort: seat?.effort ?? "" }, { use: "chat" });
  const nameOf = (text: string): string => {
    const named = seatOf(text);
    return named === null ? text : seatName(named);
  };
  const save = useMutation({
    mutationFn: (seat: string | null) => sendJson<AgentsOverview>(AGENT_PATHS.scheduleDefault, "PUT", { seat }),
    onSuccess: (saved) => { queryClient.setQueryData(QUERY_KEYS.agents, saved); },
  });
  return (
    <Section title={t("scheduleAgent.title")}>
      <SettingRow label={t("scheduleAgent.label")} hint={t("scheduleAgent.hint")}>
        {(labelId) => (
          <QueryState isPending={overview.isPending} error={overview.error} hasData={overview.data !== undefined} onRetry={() => void overview.refetch()}>
            <Stack gap={4}>
              <Select
                aria-labelledby={labelId}
                value={chosen ?? FIRST_ABLE}
                onChange={(value) => { save.mutate(value === null || value === FIRST_ABLE ? null : value); }}
                nothingFoundMessage={tCommon("states.noMatch")}
                allowDeselect={false}
                searchable
                disabled={save.isPending}
                // A seat written elsewhere may say more than the list offers, such as an effort; it stays as it was written.
                data={[{ value: FIRST_ABLE, label: t("scheduleAgent.first") }, ...withSaved(choices, [chosen], nameOf)]}
              />
              {offer.agentFlag === AGENT_FLAGS.gone ? (
                <Text size="xs" c="orange" role="status">
                  {tAgents("seat.gone", { agent: offer.title })}
                </Text>
              ) : (
                <ModelFlag seat={seat} />
              )}
            </Stack>
          </QueryState>
        )}
      </SettingRow>
      <SaveProblem error={save.error} />
    </Section>
  );
};
