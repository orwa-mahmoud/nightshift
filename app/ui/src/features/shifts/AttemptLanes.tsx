import type { CandidateChoiceResponse, CompetitionAgent, CompetitionVerdict, ItemCompetition, ShiftDetail } from "@contracts/shifts";
import { CANDIDATE_STATES, SHIFT_PATHS, SHIFT_PLACES, VERDICT_STANDINGS } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Code, Group, MultiSelect, Paper, Select, Stack, Table, Text, Textarea } from "@mantine/core";
import { errorCodeOf, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { recordFileUrl } from "@shared/records/paths";
import { withKeys } from "@shared/ui/keys";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The line each verdict reads as, by whether it was taken or only recommended and whether it combines others. */
const VERDICT_KEYS = {
  chosen: { alone: "attempts.taken", combined: "attempts.takenWith" },
  recommended: { alone: "attempts.recommended", combined: "attempts.recommendedWith" },
} as const;

const STATE_COLOURS = { [CANDIDATE_STATES.waiting]: "gray", [CANDIDATE_STATES.running]: "blue", [CANDIDATE_STATES.ended]: "teal", [CANDIDATE_STATES.stopped]: "orange" } as const;

/** The verdict in one line: what was taken or recommended, and what it combines. */
const VerdictLine = ({ verdict }: Readonly<{ verdict: CompetitionVerdict }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const combined = verdict.with.length > 0;
  const chosen = verdict.standing === VERDICT_STANDINGS.chosen;
  const key = VERDICT_KEYS[chosen ? "chosen" : "recommended"][combined ? "combined" : "alone"];
  return (
    <Stack gap={2} data-testid="attempt-verdict" data-standing={verdict.standing}>
      <Text size="sm" fw={600}>
        {t(key, { take: verdict.take, with: verdict.with.join(", ") })}
      </Text>
      <Text size="xs" c="dimmed">
        {t("attempts.by", { by: verdict.by, at: verdict.at })}
      </Text>
      {verdict.why !== "" && (
        <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {verdict.why}
        </Text>
      )}
    </Stack>
  );
};

const LaneRow = ({ projectId, lane, taken }: Readonly<{ projectId: string; lane: CompetitionAgent; taken: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  return (
    <Table.Tr data-testid="attempt-lane" data-lane={lane.number} data-state={lane.state} data-taken={taken}>
      <Table.Td>
        <Text size="sm" fw={taken ? 700 : 400}>
          {t("attempts.lane", { number: lane.number })}
        </Text>
      </Table.Td>
      <Table.Td>
        <Text size="sm" dir="ltr">
          {lane.seat === "" ? t("attempts.ownWorker") : lane.seat}
        </Text>
      </Table.Td>
      <Table.Td>
        <Badge size="sm" variant="light" color={STATE_COLOURS[lane.state]}>
          {t(`attempts.states.${lane.state}`)}
        </Badge>
      </Table.Td>
      <Table.Td>{lane.branch === "" ? "—" : <Code dir="ltr">{lane.branch}</Code>}</Table.Td>
      <Table.Td style={{ fontVariantNumeric: "tabular-nums" }}>{lane.commits === "" ? "—" : lane.commits}</Table.Td>
      <Table.Td>
        {lane.account === null ? (
          <Text size="sm" c="dimmed">
            {t("attempts.noAccount")}
          </Text>
        ) : (
          <Anchor size="sm" href={recordFileUrl(projectId, lane.account)} target="_blank" rel="noreferrer">
            {t("attempts.account")}
          </Anchor>
        )}
      </Table.Td>
    </Table.Tr>
  );
};

/** The person's own choice among the attempts that were made: one to take, others to bring parts from, and why. */
const Choice = ({ projectId, shift, attempts }: Readonly<{ projectId: string; shift: ShiftDetail; attempts: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const made = attempts.candidates.filter((lane) => lane.state !== CANDIDATE_STATES.waiting);
  const [open, setOpen] = useState(false);
  const [take, setTake] = useState<string | null>(null);
  const [combine, setCombine] = useState<string[]>([]);
  const [why, setWhy] = useState("");
  const send = useMutation({
    mutationFn: () =>
      sendJson<CandidateChoiceResponse>(fillPath(SHIFT_PATHS.itemCompetition, { projectId, shiftId: shift.id, itemId: attempts.itemId }), "POST", {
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
  const options = made.map((lane) => ({ value: String(lane.number), label: t("attempts.lane", { number: lane.number }) }));
  if (!open) {
    return (
      <Group gap="sm">
        <Button size="compact-sm" variant="light" onClick={() => { setOpen(true); }}>
          {t("attempts.choose")}
        </Button>
        {send.isSuccess && (
          <Text size="xs" c="teal" role="status">
            {t("attempts.chosen")}
          </Text>
        )}
      </Group>
    );
  }
  return (
    <Paper withBorder radius="md" p="sm" data-testid="attempt-choice">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          send.mutate();
        }}
      >
        <Stack gap="sm">
          <Select label={t("attempts.take")} data={options} value={take} onChange={(value) => { setTake(value); setCombine(combine.filter((other) => other !== value)); }} allowDeselect={false} />
          <MultiSelect label={t("attempts.with")} data={options.filter((option) => option.value !== take)} value={combine} onChange={setCombine} clearable />
          <Textarea label={t("attempts.why")} description={t("attempts.whyHelp")} value={why} onChange={(event) => { setWhy(event.currentTarget.value); }} autosize minRows={2} />
          {send.error !== null && (
            <Alert color="red" variant="light" role="alert">
              {t("attempts.failed")} {tCommon(`errors.${errorCodeOf(send.error)}`)}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            <Button variant="default" size="compact-sm" onClick={() => { setOpen(false); }}>
              {t("attempts.cancel")}
            </Button>
            <Button type="submit" size="compact-sm" disabled={take === null || why.trim() === ""} loading={send.isPending}>
              {t("attempts.confirm")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Paper>
  );
};

/** Who judges, in the person's words. */
const useJudgeWords = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  return (judge: ItemCompetition["judge"]): string => {
    const others = [...(judge.coordinator ? [t("attempts.judge.coordinator")] : []), ...judge.models];
    if (!judge.person) return others.join(", ");
    return others.length === 0 ? t("attempts.judge.person") : t("attempts.judge.personAfter", { others: others.join(", ") });
  };
};

/** One item's attempts: what it asked for, each lane, the judges, the verdict in force and the ones before it. */
const ItemLanes = ({ projectId, shift, attempts }: Readonly<{ projectId: string; shift: ShiftDetail; attempts: ItemCompetition }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const judgeWords = useJudgeWords();
  const item = shift.items.find((candidate) => candidate.id === attempts.itemId);
  const chosen = attempts.verdicts.findLast((verdict) => verdict.standing === VERDICT_STANDINGS.chosen);
  const shown = chosen ?? attempts.verdicts.at(-1);
  const earlier = attempts.verdicts.filter((verdict) => verdict !== shown);
  const live = shift.place === SHIFT_PLACES.live;
  const waits = live && chosen === undefined && attempts.judge.person;
  return (
    <Paper withBorder radius="md" p="md" component="section" data-testid="item-attempts" data-item={attempts.itemId}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="wrap" gap="xs">
          <Text size="sm" fw={600}>
            {item === undefined ? attempts.itemId : `${String(item.number)}. ${item.title}`}
          </Text>
          <Text size="xs" c="dimmed">
            {t("attempts.asked", { count: attempts.count, pace: t(`attempts.pace.${attempts.pace}`), judge: judgeWords(attempts.judge) })}
          </Text>
        </Group>
        <Table.ScrollContainer minWidth={560}>
          <Table verticalSpacing={4} withRowBorders={false}>
            <Table.Thead>
              <Table.Tr>
                {(["attempt", "by", "state", "branch", "commits", "account"] as const).map((column) => (
                  <Table.Th key={column}>{t(`attempts.columns.${column}`)}</Table.Th>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {attempts.candidates.map((lane) => (
                <LaneRow key={lane.number} projectId={projectId} lane={lane} taken={chosen?.take === lane.number} />
              ))}
            </Table.Tbody>
          </Table>
        </Table.ScrollContainer>
        {attempts.judges.length > 0 && (
          <Group gap="xs" wrap="wrap">
            {attempts.judges.map((judge) => (
              <Badge key={judge.number} size="sm" variant="light" color={STATE_COLOURS[judge.state]} tt="none" data-testid="attempt-judge">
                {t("attempts.judgeLane", { number: judge.number })} · {judge.seat} · {t(`attempts.states.${judge.state}`)}
              </Badge>
            ))}
          </Group>
        )}
        {shown === undefined ? (
          <Text size="sm" c="dimmed">
            {t("attempts.noVerdict")}
          </Text>
        ) : (
          <VerdictLine verdict={shown} />
        )}
        {waits && (
          <Text size="sm" c="orange" role="status" data-testid="attempt-waits">
            {t("attempts.waitsForYou")}
          </Text>
        )}
        {live && <Choice projectId={projectId} shift={shift} attempts={attempts} />}
        {earlier.length > 0 && (
          <Stack gap="xs">
            <Text size="xs" c="dimmed">
              {t("attempts.earlier")}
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

/** The lanes and the verdict of every item of the shift that was set for several attempts; nothing for a shift with none. */
export const AttemptLanes = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  if (shift.competitions.length === 0) return null;
  return (
    <Stack gap="sm" data-testid="attempt-lanes">
      <Text component="h3" size="sm" fw={600} m={0}>
        {t("attempts.title")}
      </Text>
      {shift.competitions.map((attempts) => (
        <ItemLanes key={attempts.itemId} projectId={projectId} shift={shift} attempts={attempts} />
      ))}
    </Stack>
  );
};
