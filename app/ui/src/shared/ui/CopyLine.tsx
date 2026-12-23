import { ActionIcon, Code, CopyButton, Group, Tooltip } from "@mantine/core";
import { IconCheck, IconCopy } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** A command or a link to use outside the app, with a button that copies it. */
export const CopyLine = ({ value }: Readonly<{ value: string }>) => {
  const { t } = useTranslation();
  return (
    <Group gap={4} wrap="nowrap">
      <Code block dir="ltr" style={{ flex: 1 }}>{value}</Code>
      <CopyButton value={value}>
        {({ copied, copy }) => (
          <Tooltip label={t(copied ? "copyLine.copied" : "copyLine.copy")}>
            <ActionIcon variant="subtle" aria-label={t(copied ? "copyLine.copied" : "copyLine.copy")} onClick={copy}>
              {copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
            </ActionIcon>
          </Tooltip>
        )}
      </CopyButton>
    </Group>
  );
};
