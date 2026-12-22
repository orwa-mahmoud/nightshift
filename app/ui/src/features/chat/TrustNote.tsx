import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Code, Stack, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useTranslation } from "react-i18next";

/** The agent refused to work in a folder the person has not told it to trust: where it asks them, then they send again. */
export const TrustNote = ({ host, folder, command }: Readonly<{ host: string; folder: string; command: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Stack gap={4} data-testid="chat-note" data-note="trust">
      <Text size="sm" c="red" style={{ overflowWrap: "anywhere" }}>
        {t("thread.trust.needed", { agent: useAgentTitle()(host), folder: leftToRight(folder) })}
      </Text>
      <Text size="sm">{t("thread.trust.run")}</Text>
      <Code block dir="ltr">{command}</Code>
    </Stack>
  );
};
