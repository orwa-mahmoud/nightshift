import { AGENT_PATHS, type AgentsOverview } from "@contracts/agents";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Select } from "@mantine/core";
import { useAgentsOverview, useModelChoices } from "@shared/agents/use-agents";
import { sendJson } from "@shared/api/client";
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
  const queryClient = useQueryClient();
  const chosen = useAgentsOverview().data?.scheduleDefault ?? null;
  const choices = useModelChoices({ connections: true, role: MODEL_ROLES.coordinator, keep: [chosen] });
  const save = useMutation({
    mutationFn: (seat: string | null) => sendJson<AgentsOverview>(AGENT_PATHS.scheduleDefault, "PUT", { seat }),
    onSuccess: (saved) => { queryClient.setQueryData(QUERY_KEYS.agents, saved); },
  });
  // A seat written elsewhere may say more than the list offers, such as an effort; it stays as it was written.
  const listed = chosen === null || choices.some((choice) => choice.value === chosen) ? choices : [{ value: chosen, label: chosen }, ...choices];
  return (
    <Section title={t("scheduleAgent.title")}>
      <SettingRow label={t("scheduleAgent.label")} hint={t("scheduleAgent.hint")}>
        {(labelId) => (
          <Select
            aria-labelledby={labelId}
            value={chosen ?? FIRST_ABLE}
            onChange={(value) => { save.mutate(value === null || value === FIRST_ABLE ? null : value); }}
            allowDeselect={false}
            searchable
            disabled={save.isPending}
            data={[{ value: FIRST_ABLE, label: t("scheduleAgent.first") }, ...listed]}
          />
        )}
      </SettingRow>
      <SaveProblem error={save.error} />
    </Section>
  );
};
