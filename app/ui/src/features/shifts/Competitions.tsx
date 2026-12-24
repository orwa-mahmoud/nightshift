import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { CandidateChoiceResponse, CompetitionAgent, CompetitionVerdict, ItemCompetition, ShiftDetail } from "@contracts/shifts";
import { CANDIDATE_STATES, SHIFT_PATHS, SHIFT_PLACES, VERDICT_STANDINGS } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Code, Group, MultiSelect, Paper, Select, Stack, Table, Text, Textarea, VisuallyHidden } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { seatOf } from "@contracts/agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { fillPath } from "@shared/api/paths";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { recordFileUrl } from "@shared/records/paths";
import { withKeys } from "@shared/ui/keys";
import { useClearButton } from "@shared/ui/use-clear-button";
import { STRATEGIES, type Strategy } from "@contracts/timeline";
import classes from "./competitions.module.css";
import { useSceneWords } from "./floor/floor-words";
import { votesOf } from "./votes";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useHeldWords } from "@shared/ui/held-words";

/** An agent and its model by the names the pickers give them; words that name no agent stay as written. */
const useSeatWords = (projectId: string): ((seat: string) => string) => {
  const nameOf = useSeatName(projectId);
  return (text) => {
    const seat = seatOf(text);
    return seat === null ? text : nameOf(seat);
  };
};

/** The line each verdict reads as, by whether it was taken or only recommended and whether it combines others. */
const VERDICT_KEYS = {
  chosen: { alone: "competition.taken", combined: "competition.takenWith" },
  recommended: { alone: "competition.recommended", combined: "competition.recommendedWith" },
} as const;

const STATE_COLOURS = { [CANDIDATE_STATES.waiting]: "gray", [CANDIDATE_STATES.running]: "blue", [CANDIDATE_STATES.ended]: "teal", [CANDIDATE_STATES.stopped]: "orange" } as const;

/** The number of the Judge a verdict's record names. */
const JUDGE_NAMED = /^judge (\d+)/u;
/** Who else a verdict's record names, in the words it keeps them in. */
const DECIDERS_NAMED: Readonly<Record<string, "competition.judge.person" | "competition.judge.coordinator" | "competition.judge.vote">> = {
  "the person": "competition.judge.person",
  "the coordinator": "competition.judge.coordinator",
  "the vote": "competition.judge.vote",
};

/** Who gave a verdict, from the words its record keeps; a name stays as written. */
const useDecider = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (by: string): string => {
    const judge = JUDGE_NAMED.exec(by)?.[1];
    if (judge !== undefined) return t("competition.judgeNumber", { number: judge });
    const known = DECIDERS_NAMED[by];
    return known === undefined ? by : t(known);
  };
};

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
        {t(key, { take: verdict.take, with: verdict.with.join(", ") })}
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
          <Anchor size="sm" href={recordFileUrl(projectId, candidate.account)} target="_blank" rel="noreferrer">
            {t("competition.account")}
          </Anchor>
        )}
      </Table.Td>
    </Table.Tr>
  );
};

/** Whether a candidate is there to be taken: its Builder ended, whatever it left. */
const isMade = ({ state }: CompetitionAgent): boolean => state === CANDIDATE_STATES.ended || state === CANDIDATE_STATES.stopped;

/** The person's own choice among the candidates that were made: one to take, others to bring parts from, and why. */
const Choice = ({ projectId, shift, competition }: Readonly<{ projectId: string; shift: ShiftDetail; competition: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const failure = useFailureText();
  const seatWords = useSeatWords(projectId);
  const queryClient = useQueryClient();
  const clearCombined = useClearButton({ label: t("competition.with") });
  const made = competition.candidates.filter(isMade);
  const [open, setOpen] = useState(false);
  const chooseButton = useOpenerFocus(open);
  const [take, setTake] = useState<string | null>(null);
  const [combine, setCombine] = useState<string[]>([]);
  const [why, setWhy] = useState("");
  useHeldWords(open && why.trim() !== "");
  const send = useMutation({
    mutationFn: () =>
      sendJson<CandidateChoiceResponse>(fillPath(SHIFT_PATHS.itemCompetition, { projectId, shiftId: shift.id, itemId: competition.itemId }), "POST", {
        take: Number(take),
        ...(combine.length === 0 ? {} : { with: combine.map(Number) }),
        why: why.trim(),
      }),
    onSuccess: () => {
      setOpen(false);
      return queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shift(projectId, shift.id) });
    },
  });
  if (made.length === 0) return null;
  const options = made.map(({ number, seat }) => ({ value: String(number), label: `${t("competition.candidate", { number })} · ${seat === "" ? t("competition.ownBuilder") : seatWords(seat)}` }));
  const lacks = (): "take" | "why" | null => {
    if (take === null) return "take";
    return why.trim() === "" ? "why" : null;
  };
  const lacking = lacks();
  const cancel = () => {
    send.reset();
    setOpen(false);
  };
  if (!open) {
    return (
      <Group gap="sm">
        <Button ref={chooseButton} size="compact-sm" variant="light" onClick={() => { setOpen(true); }}>
          {t("competition.choose")}
        </Button>
        {send.isSuccess && (
          <Text size="xs" c="teal" role="status">
            {t("competition.chosen")}
          </Text>
        )}
      </Group>
    );
  }
  return (
    <Paper withBorder radius="md" p="sm" data-testid="competition-choice">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (lacking === null) send.mutate();
        }}
      >
        <Stack gap="sm">
          <Select label={t("competition.take")} data={options} value={take} onChange={(value) => { setTake(value); setCombine(combine.filter((other) => other !== value)); }} allowDeselect={false} required autoFocus />
          {options.length > 1 && <MultiSelect label={t("competition.with")} data={options.filter((option) => option.value !== take)} value={combine} onChange={setCombine} clearable clearButtonProps={clearCombined} />}
          <Textarea label={t("competition.why")} description={t("competition.whyHelp")} value={why} onChange={(event) => { setWhy(event.currentTarget.value); }} autosize minRows={2} required dir="auto" />
          {send.error !== null && (
            <Alert color="red" variant="light" role="alert">
              {t("competition.failed")} {failure(send.error)}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            {lacking !== null && (
              <Text size="xs" c="dimmed">
                {t(`competition.lacks.${lacking}`)}
              </Text>
            )}
            <Button variant="default" size="compact-sm" onClick={cancel}>
              {t("competition.cancel")}
            </Button>
            <Button type="submit" size="compact-sm" disabled={lacking !== null} loading={send.isPending}>
              {t("competition.confirm")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Paper>
  );
};

/** Who judges, in the person's words. */
const useJudgeWords = (projectId: string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const seatWords = useSeatWords(projectId);
  return (judge: ItemCompetition["judge"]): string => {
    const others = [...(judge.coordinator ? [t("competition.judge.coordinator")] : []), ...judge.models.map(seatWords)];
    if (!judge.person) return others.join(", ");
    return others.length === 0 ? t("competition.judge.person") : t("competition.judge.personAfter", { others: others.join(", ") });
  };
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

/** One item's competition: what it asked for, each candidate, the judges, the verdict in force and the ones before it. */
const ItemCompetitionCard = ({ projectId, shift, competition }: Readonly<{ projectId: string; shift: ShiftDetail; competition: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const judgeWords = useJudgeWords(projectId);
  const item = shift.items.find((each) => each.id === competition.itemId);
  const chosen = competition.verdicts.findLast((verdict) => verdict.standing === VERDICT_STANDINGS.chosen);
  const shown = chosen ?? competition.verdicts.at(-1);
  const earlier = competition.verdicts.filter((verdict) => verdict !== shown);
  const votes = votesOf(competition);
  const strategy = competition.strategy ?? STRATEGIES.coordinator;
  const rules = { count: competition.count, pace: t(`competition.pace.${competition.pace}`), judge: judgeWords(competition.judge) };
  // Where the person has the last word, the Coordinator does not decide.
  const asked = competition.judge.person && strategy === STRATEGIES.coordinator ? t("competition.askedPlain", rules) : t("competition.asked", { ...rules, strategy: t(`competition.strategies.${strategy}`) });
  const live = shift.place === SHIFT_PLACES.live;
  // The person is asked once there is something to choose: whoever judges first has recommended one, or, when nobody does, every candidate has ended.
  const judgedFirst = competition.judge.coordinator || competition.judge.models.length > 0;
  const ready = competition.verdicts.length > 0 || (!judgedFirst && competition.candidates.every(isMade));
  const waits = live && chosen === undefined && competition.judge.person && ready;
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
        <Table verticalSpacing={4} withRowBorders={false} className={classes.candidates}>
          <Table.Thead>
            <Table.Tr>
              {(["candidate", "by", "state", "branch", "commits", "account"] as const).map((column) => (
                <Table.Th key={column}>{t(`competition.columns.${column}`)}</Table.Th>
              ))}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {competition.candidates.map((candidate) => (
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
        {live && <Choice projectId={projectId} shift={shift} competition={competition} />}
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

/** The candidates, Judges, votes and verdict of every item of the shift that has a competition; nothing for a shift with none. */
export const Competitions = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift.competitions.length === 0) return null;
  return (
    <Stack gap="sm" data-testid="competitions">
      <Text component="h3" size="sm" fw={600} m={0}>
        {t("competition.title")}
      </Text>
      {shift.competitions.map((competition) => (
        <ItemCompetitionCard key={competition.itemId} projectId={projectId} shift={shift} competition={competition} />
      ))}
    </Stack>
  );
};
