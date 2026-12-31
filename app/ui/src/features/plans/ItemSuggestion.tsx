import type { WorkSuggestion } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useActionClick } from "@shared/catalog/use-action-click";
import { Inset } from "@shared/ui/Inset";
import { StateView } from "@shared/ui/StateView";
import { IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { useSeatName } from "@shared/agents/use-seat-name";

/** What an agent suggested for one item, and the two clicks that take it or let it go. */
export const ItemSuggestion = ({ projectId, planKey, suggestion }: Readonly<{ projectId: string; planKey: string; suggestion: WorkSuggestion }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const nameOf = useSeatName(projectId);
  const taking = useActionClick(PLAN_ACTIONS.accept);
  const ignoring = useActionClick(PLAN_ACTIONS.ignore);
  const named = { projectId, planKey, items: [suggestion.item] };
  const problem = taking.problem ?? ignoring.problem;
  const empty = suggestion.seat === null && suggestion.files.length === 0;
  return (
    <Inset data-testid="item-suggestion">
      <Stack gap={6}>
        <Group gap="xs" justify="space-between" wrap="nowrap" align="flex-start">
          <Group gap="xs" wrap="nowrap" align="flex-start">
            <IconSparkles size={16} style={{ flex: "none", marginTop: 2 }} aria-hidden />
            <Text size="sm" fw={500}>
              {suggestion.seat === null ? t("suggest.unsure") : t("suggest.builder", { agent: nameOf(suggestion.seat) })}
            </Text>
          </Group>
          <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
            <Button size="compact-xs" variant="subtle" color="gray" loading={ignoring.pending} disabled={taking.pending} onClick={() => { ignoring.send(named); }}>
              {t("suggest.ignore")}
            </Button>
            {!empty && (
              <Button size="compact-xs" variant="light" loading={taking.pending} disabled={ignoring.pending} onClick={() => { taking.send(named); }}>
                {t("suggest.accept")}
              </Button>
            )}
          </Group>
        </Group>
        <Text size="sm" dir="auto">{suggestion.why}</Text>
        {suggestion.files.length > 0 && (
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {t("suggest.files", { files: format.names(suggestion.files) })}
          </Text>
        )}
        {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
      </Stack>
    </Inset>
  );
};
