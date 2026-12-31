import { type CompetitionAgent, type CompetitionVerdict, type ItemCompetition, type ShiftDetail, CANDIDATE_STATES, SHIFT_PLACES, VERDICT_STANDINGS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Code, Group, Paper, Stack, Table, Text, VisuallyHidden } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { RecordFileLink } from "@shared/records/RecordFileLink";
import { SortHead } from "@shared/table/SortHead";
import { useRowOrder } from "@shared/table/use-row-order";
import { withKeys } from "@shared/ui/keys";
import { OnPage } from "@shared/ui/OnPage";
import { STRATEGIES, type Strategy } from "@contracts/timeline";
import classes from "./competitions.module.css";
import { useSceneWords } from "./floor/floor-words";
import { votesOf } from "./votes";
import { useTranslation } from "react-i18next";
import { CandidateChoice } from "./CandidateChoice";
import { useDecider, useJudgeWords, useSeatWords } from "./competition-words";

/** The line each verdict reads as, by whether it was taken or only recommended and whether it combines others. */
const VERDICT_KEYS = {
  chosen: { alone: "competition.taken", combined: "competition.takenWith" },
  recommended: { alone: "competition.recommended", combined: "competition.recommendedWith" },
} as const;

const STATE_COLOURS = { [CANDIDATE_STATES.waiting]: "gray", [CANDIDATE_STATES.running]: "blue", [CANDIDATE_STATES.ended]: "teal", [CANDIDATE_STATES.stopped]: "orange" } as const;

/** The verdict in one line: what was taken or recommended, and what it combines. */
const VerdictLine = ({ verdict }: Readonly<{ verdict: CompetitionVerdict }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const decider = useDecider();
  const combined = verdict.with.length > 0;
  const chosen = verdict.standing === VERDICT_STANDINGS.chosen;
  const key = VERDICT_KEYS[chosen ? "chosen" : "recommended"][combined ? "combined" : "alone"];
  return (
    <Stack gap={2} data-testid="competition-verdict" data-standing={verdict.standing}>
      <Text size="sm" fw={600}>
        {t(key, { take: verdict.take, with: format.names(verdict.with) })}
      </Text>
      <Text size="xs" c="dimmed">
        {t("competition.by", { by: decider(verdict.by), at: format.span(verdict.at) })}
      </Text>
      {verdict.why !== "" && (
        <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {verdict.why}
        </Text>
      )}
    </Stack>
  );
};

const CandidateRow = ({ projectId, candidate, taken }: Readonly<{ projectId: string; candidate: CompetitionAgent; taken: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const seatWords = useSeatWords(projectId);
  return (
    <Table.Tr data-testid="competition-candidate" data-candidate={candidate.number} data-state={candidate.state} data-taken={taken}>
      <Table.Td>
        <Text size="sm" fw={taken ? 700 : 400}>
          {t("competition.candidate", { number: candidate.number })}
        </Text>
      </Table.Td>
      <Table.Td>
        <Text size="sm">
          {candidate.seat === "" ? t("competition.ownBuilder") : seatWords(candidate.seat)}
        </Text>
      </Table.Td>
      <Table.Td>
        <Badge size="sm" variant="light" color={STATE_COLOURS[candidate.state]} style={{ flex: "none" }} miw="max-content">
          {t(`competition.states.${candidate.state}`)}
        </Badge>
      </Table.Td>
      <Table.Td data-none={candidate.branch === ""}>{candidate.branch === "" ? "—" : <Code dir="ltr">{candidate.branch}</Code>}</Table.Td>
      <Table.Td data-none={candidate.commits === ""} style={{ fontVariantNumeric: "tabular-nums" }}>
        <VisuallyHidden>{t("competition.columns.commits")} </VisuallyHidden>
        {candidate.commits === "" ? "—" : candidate.commits}
      </Table.Td>
      <Table.Td data-none={candidate.account === null}>
        {candidate.account === null ? (
          <Text size="sm" c="dimmed">
            {t("competition.noAccount")}
          </Text>
        ) : (
          <RecordFileLink projectId={projectId} path={candidate.account} size="sm">
            {t("competition.account")}
          </RecordFileLink>
        )}
      </Table.Td>
    </Table.Tr>
  );
};

/** The Judges of a competition, each with the agent it is and how it stands; once the shift is filed, as the vote's record names them. */
const Judges = ({ projectId, competition }: Readonly<{ projectId: string; competition: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const seatWords = useSeatWords(projectId);
  const { judges, judging } = competition;
  const named = judges.length > 0 ? judges : (judging?.judges ?? []).map((judge) => ({ ...judge, state: CANDIDATE_STATES.ended }));
  if (named.length === 0) return null;
  return (
    <Group gap="xs" wrap="wrap">
      {named.map((judge) => (
        <Badge key={judge.number} size="sm" variant="light" color={STATE_COLOURS[judge.state]} tt="none" data-testid="competition-judge">
          {t("competition.judgeNumber", { number: judge.number })} · {seatWords(judge.seat)} · {t(`competition.states.${judge.state}`)}
        </Badge>
      ))}
    </Group>
  );
};

/** What the Judges' word has come to, then each vote and round or each recommendation, in the words the floor uses. */
const Votes = ({ strategy, result, count }: Readonly<{ strategy: Strategy } & NonNullable<ReturnType<typeof votesOf>>>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const words = useSceneWords();
  return (
    <Stack gap="xs" data-testid="competition-votes">
      {result.length > 0 && <Text size="sm" fw={500}>{result.map(words.say).join(" ")}</Text>}
      <Stack gap={2}>
        <Text size="xs" fw={600} c="dimmed">
          {t(strategy === STRATEGIES.coordinator ? "competition.advice" : "competition.votes")}
        </Text>
        <Stack component="ol" gap={2} m={0} p={0} style={{ listStyle: "none" }}>
          {count.map(words.say).map((line) => (
            <Text component="li" key={line} size="sm">
              {line}
            </Text>
          ))}
        </Stack>
      </Stack>
    </Stack>
  );
};

/** Whether a candidate is there to be taken: its Builder ended, whatever it left. */
const isMade = ({ state }: CompetitionAgent): boolean => state === CANDIDATE_STATES.ended || state === CANDIDATE_STATES.stopped;

/** The columns of a competition's candidates. */
const CANDIDATE_COLUMNS = ["candidate", "by", "state", "branch", "commits", "account"] as const;
/** The one that only leads to a file. */
const ACCOUNT_COLUMN = "account";

/** The competition waits for the person to choose. They are asked once there is something to choose: whoever judges first has recommended one, or, when nobody does, every candidate has ended. */
const waitsForPerson = ({ place }: ShiftDetail, { judge, verdicts, candidates }: ItemCompetition): boolean => {
  if (place !== SHIFT_PLACES.live || !judge.person || verdicts.some(({ standing }) => standing === VERDICT_STANDINGS.chosen)) return false;
  return verdicts.length > 0 || (!judge.coordinator && judge.models.length === 0 && candidates.every(isMade));
};

/** One item's competition: what it asked for, each candidate, the judges, the verdict in force and the ones before it. */
export const ItemCompetitionCard = ({ projectId, shift, competition }: Readonly<{ projectId: string; shift: ShiftDetail; competition: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const judgeWords = useJudgeWords(projectId);
  const seatWords = useSeatWords(projectId);
  const { rows: candidates, head } = useRowOrder(competition.candidates, {
    candidate: ({ number }) => number,
    by: ({ seat }) => (seat === "" ? t("competition.ownBuilder") : seatWords(seat)),
    state: ({ state }) => t(`competition.states.${state}`),
    branch: ({ branch }) => branch || null,
    commits: ({ commits }) => (commits === "" ? null : Number(commits)),
  });
  const item = shift.items.find((each) => each.id === competition.itemId);
  const chosen = competition.verdicts.findLast((verdict) => verdict.standing === VERDICT_STANDINGS.chosen);
  const shown = chosen ?? competition.verdicts.at(-1);
  const earlier = competition.verdicts.filter((verdict) => verdict !== shown);
  const votes = votesOf(competition);
  const strategy = competition.strategy ?? STRATEGIES.coordinator;
  const rules = { count: competition.count, pace: t(`competition.pace.${competition.pace}`), judge: judgeWords(competition.judge) };
  // Where the person has the last word, the Coordinator does not decide.
  const asked = competition.judge.person && strategy === STRATEGIES.coordinator ? t("competition.askedPlain", rules) : t("competition.asked", { ...rules, strategy: t(`competition.strategies.${strategy}`) });
  const made = competition.candidates.filter(isMade);
  const live = shift.place === SHIFT_PLACES.live;
  const waits = waitsForPerson(shift, competition);
  return (
    <Paper withBorder radius="md" p="md" component="section" data-testid="item-competition" data-item={competition.itemId}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="wrap" gap="xs">
          <Text size="sm" fw={600}>
            {item === undefined ? t("competition.itemGone") : <InlineText text={`${String(item.number)}. ${item.title}`} />}
          </Text>
          <Text size="xs" c="dimmed">
            {asked}
          </Text>
        </Group>
        <Table className={classes.candidates}>
          <Table.Thead>
            <Table.Tr>
              {CANDIDATE_COLUMNS.map((column) =>
                column === ACCOUNT_COLUMN ? <Table.Th key={column}>{t(`competition.columns.${column}`)}</Table.Th> : <SortHead key={column} head={head(column)}>{t(`competition.columns.${column}`)}</SortHead>,
              )}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {candidates.map((candidate) => (
              <CandidateRow key={candidate.number} projectId={projectId} candidate={candidate} taken={chosen?.take === candidate.number} />
            ))}
          </Table.Tbody>
        </Table>
        <Judges projectId={projectId} competition={competition} />
        {shown === undefined ? (
          <Text size="sm" c="dimmed">
            {t("competition.noVerdict")}
          </Text>
        ) : (
          <VerdictLine verdict={shown} />
        )}
        {votes !== null && <Votes strategy={strategy} {...votes} />}
        {waits && votes === null && (
          <Text size="sm" c="orange" role="status" data-testid="competition-waits">
            {t("competition.waitsForYou")}
          </Text>
        )}
        {live && made.length > 0 && <CandidateChoice projectId={projectId} shiftId={shift.id} itemId={competition.itemId} made={made} />}
        {earlier.length > 0 && (
          <Stack gap="xs">
            <Text size="xs" c="dimmed">
              {t("competition.earlier")}
            </Text>
            {withKeys(earlier, (verdict) => `${verdict.at} ${verdict.by} ${String(verdict.take)}`).map(({ key, item: verdict }) => (
              <VerdictLine key={key} verdict={verdict} />
            ))}
          </Stack>
        )}
      </Stack>
    </Paper>
  );
};

/** The candidates, Judges, votes and verdict of the items of the shift that have a competition: those that wait for the person, or the others; nothing when there are none. */
export const Competitions = ({ projectId, shift, waiting = false }: Readonly<{ projectId: string; shift: ShiftDetail; waiting?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const shown = shift.competitions.filter((competition) => waitsForPerson(shift, competition) === waiting);
  if (shown.length === 0) return null;
  return (
    <Stack gap="sm" data-testid="competitions">
      <OnPage>
        <Text component="h3" size="sm" fw={600} m={0}>
          {t("competition.title")}
        </Text>
      </OnPage>
      {shown.map((competition) => (
        <ItemCompetitionCard key={competition.itemId} projectId={projectId} shift={shift} competition={competition} />
      ))}
    </Stack>
  );
};
