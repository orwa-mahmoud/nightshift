import type { Proposal, ProposalResponse } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Paper, Select, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import surfaces from "@shared/ui/surfaces.module.css";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { nameIn } from "../council/requests";
import { authorIn, disagrees, responsesTo } from "./requests";

const POSITION_FLAGS = { agrees: "agrees", disagrees: "disagrees", none: "none" } as const;

const flagOf = (response: ProposalResponse) => {
  if (response.agrees === null) return POSITION_FLAGS.none;
  return response.agrees ? POSITION_FLAGS.agrees : POSITION_FLAGS.disagrees;
};

const FLAG_COLOURS = { agrees: "teal", disagrees: "red", none: "gray" } as const;

/** One revision's text, and what each participant said about it; one who does not hold it stands out. */
const RevisionColumn = ({ proposal, number, participants }: Readonly<{ proposal: Proposal; number: number; participants: readonly CouncilParticipant[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const revision = proposal.revisions.find((candidate) => candidate.number === number);
  if (revision === undefined) return null;
  const responses = responsesTo(proposal, number);
  return (
    <Stack gap={6} data-testid="board-revision" data-revision={number} data-flag={disagrees(responses) ? POSITION_FLAGS.disagrees : undefined}>
      <Text size="xs" c="dimmed">
        {t("board.compare.byAt", { number, by: authorIn(participants, revision.by, t("council.entries.owner")), at: format.dateTime(revision.at) })}
        {revision.planRevision !== null && ` · ${t("board.compare.against", { revision: revision.planRevision })}`}
      </Text>
      <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        {revision.text}
      </Text>
      {responses.length === 0 ? (
        <Text size="xs" c="dimmed">{t("board.compare.noResponses")}</Text>
      ) : (
        responses.map((response, index) => {
          const flag = flagOf(response);
          return (
            <Paper key={`${response.participant}-${response.stage}-${String(index)}`} p="xs" radius="sm" className={surfaces.solid} data-testid="board-response" data-flag={flag}>
              <Group gap={6} justify="space-between" wrap="nowrap">
                <Text size="xs" fw={600}>
                  {t("board.compare.response", { participant: nameIn(participants, response.participant), stage: t(`board.stages.${response.stage}`) })}
                </Text>
                <Badge size="xs" variant="light" color={FLAG_COLOURS[flag]}>
                  {t(`board.compare.positions.${flag}`)}
                </Badge>
              </Group>
              <Text size="xs" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
                {response.text}
              </Text>
            </Paper>
          );
        })
      )}
    </Stack>
  );
};

/** Two revisions of a proposal side by side, each with its responses; by default the one before the latest and the latest. */
export const CompareRevisions = ({ proposal, participants }: Readonly<{ proposal: Proposal; participants: readonly CouncilParticipant[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const numbers = proposal.revisions.map((revision) => revision.number);
  const latest = numbers.at(-1) ?? null;
  const [left, setLeft] = useState<number | null>(numbers.at(-2) ?? latest);
  const [right, setRight] = useState<number | null>(latest);
  const data = numbers.map((number) => ({ value: String(number), label: t("board.compare.revision", { number }) }));
  const place = { title: proposal.title };
  const pick = (value: string | null) => (value === null ? null : Number(value));
  return (
    <Stack gap="xs" data-testid="board-compare">
      <Group grow>
        <Select size="xs" label={t("board.compare.left")} aria-label={t("board.compare.leftOf", place)} data={data} value={left === null ? null : String(left)} onChange={(value) => { setLeft(pick(value)); }} comboboxProps={{ withinPortal: false }} />
        <Select size="xs" label={t("board.compare.right")} aria-label={t("board.compare.rightOf", place)} data={data} value={right === null ? null : String(right)} onChange={(value) => { setRight(pick(value)); }} comboboxProps={{ withinPortal: false }} />
      </Group>
      <SimpleGrid cols={2} spacing="sm">
        {left !== null && <RevisionColumn proposal={proposal} number={left} participants={participants} />}
        {right !== null && <RevisionColumn proposal={proposal} number={right} participants={participants} />}
      </SimpleGrid>
    </Stack>
  );
};
