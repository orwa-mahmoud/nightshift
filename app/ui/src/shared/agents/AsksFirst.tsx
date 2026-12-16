import { NAMESPACES } from "@core/constants";
import { Code, Group, Stack, Text } from "@mantine/core";
import { IconAlertCircle } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useAgentTitle } from "./use-agents";

/** An agent whose commands would be refused in the background, since it asks first and nobody is there, with the file that changes it. */
export const AsksFirst = ({ host, file }: Readonly<{ host: string; file: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  return (
    <Stack gap={4} data-testid="asks-first" data-host={host}>
      <Group gap="sm" wrap="nowrap" align="flex-start">
        <IconAlertCircle size={18} style={{ flex: "none", marginTop: 2 }} aria-hidden color="var(--mantine-color-orange-text)" />
        <Text size="sm">{t("asksFirst", { agent: title(host) })}</Text>
      </Group>
      <Code block dir="ltr" ms={30}>{file}</Code>
    </Stack>
  );
};
