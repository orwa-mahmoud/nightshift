import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button, Code, Group, Stack, Text } from "@mantine/core";
import { useProjectSession } from "./use-project-session";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

/** The command's own lines, behind Show details: closed after it worked, open after it did not. */
export const CommandDetails = ({ said, startsOpen }: Readonly<{ said: string; startsOpen: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [open, setOpen] = useState(startsOpen);
  useEffect(() => {
    setOpen(startsOpen);
  }, [said, startsOpen]);
  if (said === "") return null;
  return (
    <details
      open={open}
      data-testid="command-details"
      onToggle={(event) => {
        setOpen(event.currentTarget.open);
      }}
    >
      <summary>{t(open ? "hideDetails" : "showDetails")}</summary>
      <Code block dir="ltr" mt="xs" aria-label={t("said")} style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        {said}
      </Code>
    </details>
  );
};

/**
 * Opens a conversation in the project whose first message is `message`. The group holds this
 * button and leaves room beside it for another.
 */
export const AskAgentToFix = ({ projectId, message, beside }: Readonly<{ projectId: string; message: string; beside?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.assistant, t("needsAgent"));
  return (
    <Stack gap="xs">
      <Group gap="xs" wrap="wrap" data-testid="ask-agent-actions">
        <Button
          size="compact-sm"
          loading={start.isPending}
          onClick={() => {
            start.mutate(message);
          }}
        >
          {t("askAgent")}
        </Button>
        {beside}
      </Group>
      {failure !== null && (
        <Text size="sm" c="red">
          {failure}
        </Text>
      )}
    </Stack>
  );
};
