import { ActionIcon, Code, Group, Stack, Text, Tooltip } from "@mantine/core";
import { useClipboard } from "@mantine/hooks";
import { IconCheck, IconCopy } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** How long the button says that it copied. */
const COPIED_MS = 1000;

/** A command or a link to use outside the app, with a button that copies it, and says when the browser did not let it. */
export const CopyLine = ({ value }: Readonly<{ value: string }>) => {
  const { t } = useTranslation();
  const { copied, copy, error } = useClipboard({ timeout: COPIED_MS });
  const label = t(copied ? "copyLine.copied" : "copyLine.copy");
  return (
    <Stack gap={4}>
      <Group gap={4} wrap="nowrap">
        <Code block dir="ltr" style={{ flex: 1 }}>{value}</Code>
        <Tooltip label={label}>
          <ActionIcon variant="subtle" aria-label={label} onClick={() => { copy(value); }}>
            {copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
          </ActionIcon>
        </Tooltip>
      </Group>
      {error !== null && (
        <Text size="xs" c="red" role="alert">
          {t("copyLine.refused")}
        </Text>
      )}
    </Stack>
  );
};
