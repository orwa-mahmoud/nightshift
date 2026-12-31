import type { Draft, LabelsResponse } from "@contracts/drafts";
import { DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { LabelBadges } from "@shared/labels/LabelBadges";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import { DialogFooter } from "@shared/ui/DialogFooter";
import type { ReactNode } from "react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { TakenBy } from "./TakenBy";

export const STATE_COLOURS = { [DRAFT_STATES.open]: "blue", [DRAFT_STATES.planned]: "teal", [DRAFT_STATES.dropped]: "gray" } as const;

/** What a draft is and where it stands, as badges. */
export const DraftBadges = ({ draft, labels, onPriority }: Readonly<{ draft: Draft; labels: LabelsResponse; onPriority?: ((key: string) => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  return (
    <Group gap={4}>
      <Badge size="sm" variant="light" color={draft.kind === "idea" ? "yellow" : "blue"} data-testid="draft-kind">
        {t(`kind.${draft.kind}`)}
      </Badge>
      {draft.state !== DRAFT_STATES.open && (
        <Badge size="sm" variant="light" color={STATE_COLOURS[draft.state]} data-testid="draft-state">
          {t(`state.${draft.state}`)}
        </Badge>
      )}
      <LabelBadges labels={labels} priority={draft.priority} tags={draft.tags} onPriority={onPriority} />
    </Group>
  );
};

/** The drafts that must be done before this one, by their titles, the finished ones left out. */
export const waitsFor = (draft: Draft, drafts: readonly Draft[]): readonly Draft[] => drafts.filter((other) => other.state === DRAFT_STATES.open && draft.after.includes(other.id));

/** What stands between the time a draft was dropped and the reason, as its file writes them. */
const REASON_MARK = " — ";

/** One draft whole: what it is, what it holds, what it waits for, where it came from and what took it up. */
export const DraftView = ({ draft, drafts, labels, projectId, onOpen, onPriority, actions, note }: Readonly<{ draft: Draft; drafts: readonly Draft[]; labels: LabelsResponse; projectId: string; onOpen: (id: string) => void; onPriority?: ((key: string) => void) | undefined; actions: ReactNode; /** Why the last thing pressed did not go through. */ note: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const format = useFormat();
  const links = useMemo(() => recordLinks(projectId, draft.path), [projectId, draft.path]);
  const blocks = useMemo(() => parseBlocks(draft.body), [draft.body]);
  const waits = waitsFor(draft, drafts);
  const [droppedAt = "", ...why] = draft.closed.split(REASON_MARK);
  const next = drafts.filter((other) => other.state === DRAFT_STATES.open && other.after.includes(draft.id));
  const named = (list: readonly Draft[]) =>
    list.map((other, index) => (
      <span key={other.id}>
        {index > 0 && format.comma}
        <Anchor component="button" type="button" size="sm" ta="start" onClick={() => { onOpen(other.id); }}>
          <bdi>{plainWords(other.title)}</bdi>
        </Anchor>
      </span>
    ));
  return (
    <Stack gap="md" data-testid="draft-view">
      <DraftBadges draft={draft} labels={labels} onPriority={onPriority} />
      <RecordPart title={t("view.holds")} part="body">
        {blocks.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("view.empty")}
          </Text>
        ) : (
          <Blocks blocks={blocks} context={links} />
        )}
      </RecordPart>
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
        <Fact label={t("view.created")}>{format.dateTime(draft.created)}</Fact>
        {waits.length > 0 && <Fact label={t("view.after")}>{named(waits)}</Fact>}
        {next.length > 0 && <Fact label={t("view.before")}>{named(next)}</Fact>}
        {draft.from !== "" && (
          <Fact label={t("view.from")}>
            <InlineText text={draft.from} context={links} />
          </Fact>
        )}
        {draft.plan !== "" && (
          <Fact label={t("view.plan")}>
            <TakenBy projectId={projectId} draft={draft} />
          </Fact>
        )}
        {draft.closed !== "" && <Fact label={t("view.closed")}>{[format.dateTime(droppedAt), ...why].join(REASON_MARK)}</Fact>}
      </SimpleGrid>
      <DialogFooter justify="flex-start" note={note}>{actions}</DialogFooter>
    </Stack>
  );
};
