import { SESSION_PURPOSES } from "@contracts/chat";
import type { Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useProjectSession } from "@shared/chat/use-project-session";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconMessage } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** Goes on with the plan in a conversation with one agent, beside its page. */
export const TalkItThrough = ({ projectId, plan }: Readonly<{ projectId: string; plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("new.needsAgent"));
  return (
    <Section title={t("talk.label")}>
      <Stack gap="sm">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">{t("talk.about")}</Text>
          <Button size="xs" leftSection={<IconMessage size={14} />} loading={start.isPending} onClick={() => { start.mutate(t("talk.message", { name: plan.name, key: plan.key })); }}>
            {t("new.agent.go")}
          </Button>
        </Group>
        {failure !== null && <StateView state={{ kind: "failed", message: failure }} />}
      </Stack>
    </Section>
  );
};
