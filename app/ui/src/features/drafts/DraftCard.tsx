import type { Draft, LabelsResponse } from "@contracts/drafts";
import { DRAFT_KINDS } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { CardTitle } from "@shared/table/CardTitle";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { IconBulb, IconFileDescription } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { DraftBadges, waitsFor } from "./DraftView";
import { plainWords } from "@shared/markdown/parse";

const LINE_MARKER = /^\s*(?:[-*+>]|#+|\d+\.)\s+/;

/** The first line of what a draft holds, without the mark of its list or heading; empty when it holds only its title. */
const firstLine = (body: string): string => readableMarkdown(body).split("\n").map((line) => line.replace(LINE_MARKER, "").trim()).find((line) => line !== "") ?? "";

interface DraftCardProps {
  readonly draft: Draft;
  readonly drafts: readonly Draft[];
  readonly labels: LabelsResponse;
  readonly onPriority: ((priority: string) => void) | undefined;
  readonly pick: ReactNode;
  readonly actions: ReactNode;
}

/** A draft or an idea as a card of the list. */
export const DraftCard = ({ draft, drafts, labels, onPriority, pick, actions }: DraftCardProps) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const format = useFormat();
  const first = waitsFor(draft, drafts);
  const line = firstLine(draft.body);
  return (
    <Stack gap="xs" data-testid="draft-card" data-draft={draft.id}>
      <Group gap={8} wrap="nowrap" align="flex-start" justify="space-between">
        <Group gap={8} wrap="nowrap" align="flex-start" style={{ flex: 1, minWidth: 0 }}>
          {draft.kind === DRAFT_KINDS.idea ? <IconBulb size={18} color="var(--mantine-color-yellow-6)" style={{ flex: "none", marginTop: 2 }} /> : <IconFileDescription size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />}
          <CardTitle fw={600} lineClamp={3}>
            <InlineText text={draft.title} />
          </CardTitle>
        </Group>
        {pick}
      </Group>
      <DraftBadges draft={draft} labels={labels} onPriority={onPriority} />
      {line !== "" && (
        <Text size="sm" lineClamp={2}>
          <InlineText text={line} />
        </Text>
      )}
      {first.length > 0 && (
        <Text size="xs" lineClamp={2} data-testid="waits-for">
          {t("waitsFor", { titles: format.names(first.map((other) => plainWords(other.title))) })}
        </Text>
      )}
      <Text size="xs" c="dimmed">
        {t("created", { when: format.dateTime(draft.created) })}
      </Text>
      {actions}
    </Stack>
  );
};
