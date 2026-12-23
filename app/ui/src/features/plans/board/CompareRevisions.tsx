import type { Proposal } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, Select, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import surfaces from "@shared/ui/surfaces.module.css";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { nameIn } from "../council/requests";
import { titleText } from "../item-title";
import { PositionBadge, positionOf } from "./PositionBadge";
import { authorIn, disagrees, responsesTo } from "./requests";

/** One revision's text, with whether the plan has changed since it was written, and what each participant said about it; one who does not hold it stands out. */
const RevisionColumn = ({ proposal, number, planRevision, participants }: Readonly<{ proposal: Proposal; number: number; planRevision: string | null; participants: readonly CouncilParticipant[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const revision = proposal.revisions.find((candidate) => candidate.number === number);
  if (revision === undefined) return null;
  const responses = responsesTo(proposal, number);
  return (
    <Stack gap={6} data-testid="board-revision" data-revision={number} data-flag={disagrees(responses) ? "disagrees" : undefined}>
      <Text size="xs" c="dimmed">
        {t("board.compare.byAt", { number, by: authorIn(participants, revision.by, t("council.entries.owner")), at: format.dateTime(revision.at) })}
        {revision.planRevision !== null && planRevision !== null && revision.planRevision !== planRevision && ` · ${t("board.compare.earlierPlan")}`}
      </Text>
      <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        <InlineText text={revision.text} />
      </Text>
      {responses.length === 0 ? (
        <Text size="xs" c="dimmed">{t("board.compare.noResponses")}</Text>
      ) : (
        responses.map((response, index) => (
          <Paper key={`${response.participant}-${response.stage}-${String(index)}`} p="xs" radius="sm" className={surfaces.solid} data-testid="board-response" data-flag={positionOf(response)}>
            <Group gap={6} justify="space-between" wrap="nowrap">
              <Text size="xs" fw={600}>
                {t("board.compare.response", { participant: nameIn(participants, response.participant), stage: t(`board.stages.${response.stage}`) })}
              </Text>
              <PositionBadge response={response} />
            </Group>
            <Text component="div" size="xs" style={{ overflowWrap: "anywhere" }}>
              <Blocks blocks={parseBlocks(response.text)} />
            </Text>
          </Paper>
        ))
      )}
    </Stack>
  );
};

/** Two revisions of a proposal side by side, each with its responses; by default the one before the latest and the latest. An only revision stands alone. */
export const CompareRevisions = ({ proposal, planRevision, participants }: Readonly<{ proposal: Proposal; /** The plan as it stands; null once it is gone. */ planRevision: string | null; participants: readonly CouncilParticipant[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const numbers = proposal.revisions.map((revision) => revision.number);
  const latest = numbers.at(-1) ?? null;
  const [first, setFirst] = useState<number | null>(numbers.at(-2) ?? latest);
  const [second, setSecond] = useState<number | null>(latest);
  const sides = [
    { side: "first", number: first, choose: setFirst },
    { side: "second", number: second, choose: setSecond },
  ] as const;
  if (numbers.length === 1 && latest !== null) return <RevisionColumn proposal={proposal} number={latest} planRevision={planRevision} participants={participants} />;
  return (
    <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm" data-testid="board-compare">
      {sides.map(({ side, number, choose }) => (
        <Stack key={side} gap="xs">
          <Select
            size="xs"
            label={t(`board.compare.${side}`)}
            aria-label={t(`board.compare.${side}Of`, { title: titleText(proposal.title) })}
            data={numbers.map((value) => ({ value: String(value), label: t("board.compare.revision", { number: value }) }))}
            value={number === null ? null : String(number)}
            onChange={(value) => { choose(value === null ? null : Number(value)); }}
            allowDeselect={false}
          />
          {number !== null && <RevisionColumn proposal={proposal} number={number} planRevision={planRevision} participants={participants} />}
        </Stack>
      ))}
    </SimpleGrid>
  );
};
