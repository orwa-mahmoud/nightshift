import { ASK_ANSWERS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder } from "@core/direction";
import { Group, Text } from "@mantine/core";
import { useChangeWords } from "@shared/delegation/change-words";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { IconCheck, IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import type { ThreadItem } from "./chat-thread";

type Answered = Extract<ThreadItem, { kind: "note"; note: "approval" }>;

const ICON = 14;
/** The answers after which the change was not to be made. */
const REFUSALS: ReadonlySet<string> = new Set([ASK_ANSWERS.declined, ASK_ANSWERS.withdrawn]);

/** What became of a change the person was asked about, in one quiet line: allowed or declined, what it was, and its record. */
export const ApprovalNote = ({ item }: Readonly<{ item: Answered }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const says = useChangeWords();
  const projects = useProjects();
  const project = item.about.projectId === null ? undefined : projectById(projects.data, item.about.projectId)?.name;
  const what = [says(item.action, item.description, item.about.records.length > 0), item.about.subject, project].filter((part) => part !== undefined && part !== null).map(inOwnOrder).join(" · ");
  const refused = REFUSALS.has(item.answer);
  const Icon = refused ? IconX : IconCheck;
  return (
    <Group gap={6} wrap="nowrap" align="flex-start" c="dimmed" data-testid="chat-note" data-note="approval" data-answer={item.answer}>
      <Icon size={ICON} aria-hidden style={{ flex: "none", marginTop: 2 }} />
      <Text size="xs" style={{ overflowWrap: "anywhere" }}>
        {t(`answered.${item.answer}`, { what })}
        {!refused && !item.done && ` · ${item.said === null ? t("answered.notMade") : t("answered.notMadeWhy", { why: item.said })}`}
      </Text>
    </Group>
  );
};
