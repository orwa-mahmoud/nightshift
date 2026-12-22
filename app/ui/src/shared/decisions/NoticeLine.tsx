import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "../format";
import { Inlines } from "../markdown/Blocks";
import { parseInline } from "../markdown/parse";
import type { ReactNode } from "react";
import type { ProjectDecision } from "./answer";
import { conversationIn, OpenConversation } from "./OpenConversation";

/** The tag and time a notice's title opens with, which a list shows as its own date. */
const NOTICE_LEAD = /^\[notice\]\s*(?:\d{4}-\d{2}-\d{2}[^—]*—\s*)?/i;

/** What a notice says, without the tag and time its title opens with. */
export const noticeMessage = (title: string): string => {
  const message = title.replace(NOTICE_LEAD, "");
  return message.charAt(0).toLocaleUpperCase() + message.slice(1);
};

/** One notice: what it says, when it was written and where, how to open the conversation it names by a label, and what can be done with it at its end. */
export const NoticeLine = ({ notice, where, action }: Readonly<{ notice: ProjectDecision; where: readonly string[]; action?: ReactNode }>) => {
  const format = useFormat();
  const conversation = conversationIn(`${notice.title}\n${notice.text}`);
  return (
    <Group justify="space-between" wrap="nowrap" gap="md" align="flex-start" data-testid="decision-notice">
      <Stack gap={0} miw={0}>
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>
          <Inlines inline={parseInline(noticeMessage(notice.title))} />
        </Text>
        <Text size="xs" c="dimmed">
          {[notice.created === "" ? "" : format.dateTime(notice.created), ...where].filter((part) => part !== "").join(" · ")}
        </Text>
        {conversation !== null && <OpenConversation projectId={notice.projectId} label={conversation} />}
      </Stack>
      {action}
    </Group>
  );
};
