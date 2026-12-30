import type { ConversationWays } from "@contracts/sharing";
import { SHARING_PATHS } from "@contracts/sharing";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Collapse, Stack, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { CopyLine } from "../ui/CopyLine";
import { QueryState } from "../ui/QueryState";

/** The command a shared record holds in place of a conversation's own. */
const OPENER = /\bns conversation ([\w-]+)/;

/** The label of the conversation `text` says how to open; null when it names none. */
export const conversationIn = (text: string): string | null => OPENER.exec(text)?.[1] ?? null;

/** A line of a record that says only how to open its conversation. */
const OPENER_LINE = /^\*\*[^*:\n]+:\*\*[ \t]*`ns conversation [\w-]+`[ \t]*$/gm;

/** `text` without the line that names its conversation, for a page that shows the way to open it instead. */
export const withoutConversation = (text: string): string => text.replace(OPENER_LINE, "").trimEnd();

/** How to open the conversation a shared record names by its label: its own command and links, read from what this computer keeps once asked for. */
export const OpenConversation = ({ projectId, label }: Readonly<{ projectId: string; label: string }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const [opened, setOpened] = useState(false);
  const read = useQuery({
    queryKey: QUERY_KEYS.conversation(projectId, label),
    queryFn: ({ signal }) => getJson<ConversationWays>(fillPath(SHARING_PATHS.conversation, { projectId, label }), signal),
    enabled: opened,
  });
  const agents = read.data?.agents ?? [];
  return (
    <Stack gap={4} align="flex-start">
      <Button variant="subtle" size="compact-xs" aria-expanded={opened} onClick={() => { setOpened(!opened); }}>
        {t(opened ? "conversation.hide" : "conversation.show")}
      </Button>
      <Collapse expanded={opened} style={{ alignSelf: "stretch" }}>
        <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
          <Stack gap="xs" data-testid="open-conversation">
            <Text size="xs" c="dimmed">{t(agents.length === 0 ? "conversation.elsewhere" : "conversation.hint")}</Text>
            {agents.map((agent) => (
              <Stack key={agent.host} gap={4}>
                {agents.length > 1 && <Text size="xs">{agent.title}</Text>}
                {agent.ways.map((way) => <CopyLine key={way} value={way} />)}
              </Stack>
            ))}
          </Stack>
        </QueryState>
      </Collapse>
    </Stack>
  );
};
