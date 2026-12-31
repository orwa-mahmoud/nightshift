import { DECISION_STATES } from "@contracts/plans";
import { type ArchiveRequest, ITEM_BECOMES, type ItemBecomes, type LeftOpen, type ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Inset } from "@shared/ui/Inset";
import { Button, Group, Loader, Radio, Stack, Text } from "@mantine/core";
import { isListed, type ProjectDecision } from "@shared/decisions/answer";
import { DecisionStateBadge } from "@shared/decisions/DecisionCard";
import { DecisionView } from "@shared/decisions/DecisionView";
import { decisionsQuery, useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { givenBack } from "@shared/freed";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { plainWords } from "@shared/markdown/parse";
import { isPaused, owesEvidence } from "@shared/shifts/standing";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { LongTitle, useLongTitle } from "@shared/ui/LongTitle";
import { goesWithShift, useLeftWorktrees } from "@shared/worktrees/api";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { chosenForRest, type ChoicesByShift, DECISION_CHOICES, type DecisionChoice, NO_CHOICES, requestOf, type ShiftChoices, type Undecided, undecidedOf, withOnlyChoices } from "./archive-choices";
import { canGo, type Finding, type Findings, useWorktreeFindings } from "./worktree-findings";
import { WorktreeFinding } from "./WorktreeFinding";

/** One open record by its title, with the choices about it. */
const ChoiceRow = <Value extends string>({ title: words, options, chosen, onChoose }: Readonly<{ title: string; options: readonly { readonly value: Value; readonly label: string }[]; chosen: Value | undefined; onChoose: (value: Value) => void }>) => {
  const { title, toggle } = useLongTitle(words);
  return (
    <Radio.Group
      label={title}
      value={chosen ?? null}
      onChange={(value) => {
        const option = options.find((each) => each.value === value);
        if (option !== undefined) onChoose(option.value);
      }}
    >
      <Stack gap={6} mt={toggle === null ? 6 : 0}>
        {toggle}
        <Group gap="md">
          {options.map(({ value, label }) => (
            <Radio key={value} size="sm" value={value} label={label} />
          ))}
        </Group>
      </Stack>
    </Radio.Group>
  );
};

const ItemRow = ({ item, chosen, onChoose }: Readonly<{ item: LeftOpen; chosen: ItemBecomes | undefined; onChoose: (becomes: ItemBecomes) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const options = [
    { value: ITEM_BECOMES.drafts, label: t("archiving.toDrafts") },
    { value: ITEM_BECOMES.alreadyDone, label: t(`closings.${ITEM_BECOMES.alreadyDone}`) },
    { value: ITEM_BECOMES.notNeeded, label: t(`closings.${ITEM_BECOMES.notNeeded}`) },
  ];
  return <ChoiceRow<ItemBecomes> title={item.title} options={options} chosen={chosen} onChoose={onChoose} />;
};

/** Whether a decision has a record of its own to answer. */
const isAnswerable = (question: ProjectDecision | undefined): question is ProjectDecision => question !== undefined && !isListed(question);

/** An open decision, kept open or answered right there, as on the Decisions page. One that has no record of its own to answer can only be kept. */
const DecisionRow = ({ decision, question, chosen, onChoose }: Readonly<{ decision: LeftOpen; question: ProjectDecision | undefined; chosen: DecisionChoice | undefined; onChoose: (choice: DecisionChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (question !== undefined && question.state !== DECISION_STATES.open) {
    return (
      <Group gap="xs" justify="space-between" wrap="nowrap" align="flex-start">
        <LongTitle text={decision.title} />
        <DecisionStateBadge decision={question} />
      </Group>
    );
  }
  const answerable = isAnswerable(question);
  const options = [
    { value: DECISION_CHOICES.keep, label: t("archiving.keep") },
    ...(answerable ? [{ value: DECISION_CHOICES.answer, label: t("archiving.answer") }] : []),
  ];
  return (
    <Stack gap="sm">
      <ChoiceRow<DecisionChoice> title={decision.title} options={options} chosen={chosen} onChoose={onChoose} />
      {answerable && chosen === DECISION_CHOICES.answer && (
        <Inset>
          {/* The answer is read again once it is given, and the row then shows it. */}
          <DecisionView decision={question} onAnswered={() => undefined} />
        </Inset>
      )}
    </Stack>
  );
};

/** What was found in the shift's worktrees, each with what the person chooses about it. */
const ShiftWorktrees = ({ projectId, found, choices, onChange }: Readonly<{ projectId: string; found: readonly Finding[]; choices: ShiftChoices; onChange: (choices: ShiftChoices) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (found.length === 0) return null;
  return (
    <Stack gap="md">
      <Text size="sm" c="dimmed">{t("archiving.worktree.about")}</Text>
      {found.map((finding) => (
        <WorktreeFinding key={finding.path} projectId={projectId} finding={finding} stays={choices.worktrees[finding.key]} onChoose={(stays) => { onChange({ ...choices, worktrees: { ...choices.worktrees, [finding.key]: stays } }); }} />
      ))}
    </Stack>
  );
};

/** What one shift leaves open, each item and decision by name with its choices. */
const ShiftOpenWork = ({ shift, questions, choices, onChange }: Readonly<{ shift: ShiftSummary; questions: readonly ProjectDecision[]; choices: ShiftChoices; onChange: (choices: ShiftChoices) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const items = shift.leaves?.items ?? [];
  const decisions = shift.leaves?.decisions ?? [];
  return (
    <>
      {items.length > 0 && (
        <Stack gap="sm">
          <Text size="sm" c="dimmed">{t("archiving.items")}</Text>
          {items.map((item) => (
            <ItemRow key={item.id} item={item} chosen={choices.items[item.id]} onChoose={(becomes) => { onChange({ ...choices, items: { ...choices.items, [item.id]: becomes } }); }} />
          ))}
        </Stack>
      )}
      {decisions.length > 0 && (
        <Stack gap="sm">
          <Text size="sm" c="dimmed">{t("archiving.decisions")}</Text>
          {decisions.map((decision) => (
            <DecisionRow
              key={decision.id}
              decision={decision}
              question={questions.find(({ id }) => id === decision.id)}
              chosen={choices.decisions[decision.id]}
              onChoose={(choice) => { onChange({ ...choices, decisions: { ...choices.decisions, [decision.id]: choice } }); }}
            />
          ))}
        </Stack>
      )}
    </>
  );
};

const hasChoices = ({ leaves }: ShiftSummary): boolean => leaves !== null && leaves.items.length + leaves.decisions.length > 0;

/** How many open findings `shifts` leave, which go to the project by themselves. */
const findingsOf = (shifts: readonly ShiftSummary[]): number => shifts.reduce((sum, { leaves }) => sum + (leaves?.findings ?? 0), 0);

/** One shift with the choices about it so far, and what still has none. */
interface Asked {
  readonly shift: ShiftSummary;
  readonly choices: ShiftChoices;
  readonly undecided: Undecided;
  readonly worktrees: Findings;
}

const leftToChoose = ({ items, decisions, worktrees }: Undecided): number => items.length + decisions.length + worktrees.length;

const NOTHING_FOUND: Findings = { found: [], reading: false, unread: false, kept: false };

/** Whether the window has more to show of a shift than that it moves. */
const hasMore = ({ shift, worktrees }: Asked): boolean => hasChoices(shift) || worktrees.found.length > 0;

/** What stays beside the buttons: how much is left to choose, one press that chooses for all the rest, and what moves to the project. */
const ArchiveFoot = ({ asked, askable, onChange }: Readonly<{ asked: readonly Asked[]; /** How many decisions can be answered as well as kept. */ askable: number; onChange: (id: string, choices: ShiftChoices) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const all = asked.reduce((sum, { undecided }) => sum + undecided.asked, 0);
  const left = asked.reduce((sum, { undecided }) => sum + leftToChoose(undecided), 0);
  const items = asked.reduce((sum, { shift }) => sum + (shift.leaves?.items.length ?? 0), 0);
  const kept = asked.reduce((sum, { choices }) => sum + Object.values(choices.decisions).filter((choice) => choice === DECISION_CHOICES.keep).length, 0);
  const findings = findingsOf(asked.map(({ shift }) => shift));
  const noItemLeft = asked.every(({ undecided }) => undecided.items.length === 0);
  const noDecisionLeft = asked.every(({ choices, undecided }) => undecided.decisions.every((id) => choices.decisions[id] !== undefined));
  return (
    <>
      {(items > 1 || askable > 1) && (
        <Group gap="xs">
          {items > 1 && (
            <Button size="compact-sm" variant="light" disabled={noItemLeft} onClick={() => { for (const { shift, choices, undecided } of asked) onChange(shift.id, { ...choices, items: chosenForRest(choices.items, undecided.items, ITEM_BECOMES.drafts) }); }}>
              {t("archiving.allToDrafts")}
            </Button>
          )}
          {askable > 1 && (
            <Button size="compact-sm" variant="light" disabled={noDecisionLeft} onClick={() => { for (const { shift, choices, undecided } of asked) onChange(shift.id, { ...choices, decisions: chosenForRest(choices.decisions, undecided.decisions, DECISION_CHOICES.keep) }); }}>
              {t("archiving.keepAll")}
            </Button>
          )}
        </Group>
      )}
      {asked.some(({ worktrees }) => worktrees.reading) && (
        <Group gap="xs">
          <Loader size="xs" />
          <Text size="sm" role="status">{t("archiving.worktree.reading")}</Text>
        </Group>
      )}
      {asked.some(({ worktrees }) => worktrees.unread) && <Text size="sm">{t("archiving.worktree.unread")}</Text>}
      {left > 0 && <Text size="sm" role="status">{t("archiving.left", { number: left, all })}</Text>}
      {kept > 0 && <Text size="sm" c="dimmed">{t("archiving.kept", { number: kept })}</Text>}
      {findings > 0 && <Text size="sm" c="dimmed">{t("archiving.findings", { number: findings })}</Text>}
    </>
  );
};

/** What archiving `shifts` leaves behind beside what is chosen: the evidence nobody added, or one line when nothing is open. */
const LeftBehind = ({ shifts, asks }: Readonly<{ shifts: readonly ShiftSummary[]; /** Whether anything is asked about above it. */ asks: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const unknown = shifts.some(({ leaves }) => leaves === null);
  const findings = findingsOf(shifts);
  const lacking = shifts.reduce((sum, { evidenceMissing }) => sum + (evidenceMissing?.length ?? 0), 0);
  const nothing = !unknown && findings === 0 && !asks;
  return (
    <>
      {unknown && <Text size="sm">{t("archiving.unknown")}</Text>}
      {nothing && <Text size="sm">{t(shifts.length > 1 ? "archiving.nothingOpenMany" : "archiving.nothingOpen")}</Text>}
      {lacking > 0 && <Text size="sm">{t("evidenceMissing.count", { number: lacking })}</Text>}
      {shifts.some((shift) => isPaused(shift) || owesEvidence(shift)) && <Text size="sm">{t("archiving.after")}</Text>}
    </>
  );
};

/** The folders that go once the shifts are archived, as chosen so far, and the room that frees. */
const RoomFreed = ({ projectId, asked, opened }: Readonly<{ projectId: string; asked: readonly Asked[]; opened: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const left = useLeftWorktrees(projectId, opened).data;
  if (left === undefined) return null;
  const going = left.worktrees.filter((worktree) => {
    const of = asked.find(({ shift }) => shift.id === worktree.shiftId);
    if (of === undefined || of.worktrees.kept) return false;
    const finding = of.worktrees.found.find(({ path }) => path === worktree.path);
    return finding === undefined ? goesWithShift(worktree) : canGo(finding) && of.choices.worktrees[finding.key] === false;
  });
  return (
    <Text size="sm" data-testid="archive-frees">
      {going.length === 0 ? t("archiving.freesNothing") : t("archiving.frees", { count: going.length, size: format.freed(givenBack(left.gives, (piece) => going.some(({ path }) => path === piece.path))) })}
    </Text>
  );
};

interface Props {
  readonly projectId: string;
  readonly opened: boolean;
  readonly shifts: readonly ShiftSummary[];
  readonly onClose: () => void;
  /** Archives them, with what was chosen for each shift by its id. */
  readonly onConfirm: (requests: Readonly<Record<string, ArchiveRequest>>) => void;
}

/** Asks before `shifts` move to the Archive: what becomes of each item and decision they leave open, and of a worktree that holds something. Nothing moves until each has a choice. */
export const ArchiveDialog = ({ projectId, opened, shifts, onClose, onConfirm }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [choices, setChoices] = useState<ChoicesByShift>({});
  const wanted = opened && shifts.some(({ leaves }) => leaves !== null && leaves.decisions.length > 0);
  const questions = useProjectQuestions(projectId, wanted);
  // Until the decisions are read, nobody knows which of them can be answered.
  const reading = useQuery({ ...decisionsQuery(projectId), enabled: wanted }).isPending && wanted;
  const isAnswered = (id: string): boolean => questions.some((question) => question.id === id && question.state !== DECISION_STATES.open);
  const isOnlyKept = (id: string): boolean => !reading && !isAnswered(id) && !isAnswerable(questions.find((question) => question.id === id));
  const findings = useWorktreeFindings(projectId, shifts, opened);
  const asked = shifts.map((shift): Asked => {
    const worktrees = findings.get(shift.id) ?? NOTHING_FOUND;
    const chosen = withOnlyChoices(shift, choices[shift.id] ?? NO_CHOICES, isOnlyKept);
    return { shift, choices: chosen, undecided: undecidedOf(shift, chosen, worktrees.found, isAnswered), worktrees };
  });
  const change = (id: string, changed: ShiftChoices) => { setChoices((now) => ({ ...now, [id]: changed })); };
  const ready = asked.every(({ undecided, worktrees }) => leftToChoose(undecided) === 0 && !worktrees.reading);
  const askable = shifts.flatMap(({ leaves }) => leaves?.decisions ?? []).filter(({ id }) => !isAnswered(id) && !isOnlyKept(id)).length;
  const [only] = shifts;
  const many = shifts.length > 1;
  return (
    <ConfirmDialog
      opened={opened}
      size={asked.some(hasMore) ? "lg" : undefined}
      title={!many && only !== undefined ? t("archiving.title", { title: plainWords(only.title) }) : t("archiving.titleMany", { number: shifts.length })}
      action={t("archiving.label")}
      ready={ready}
      onClose={onClose}
      onConfirm={() => { onConfirm(Object.fromEntries(asked.map((each) => [each.shift.id, requestOf(each.shift, each.choices, each.worktrees.found)]))); }}
      foot={<ArchiveFoot asked={asked} askable={askable} onChange={change} />}
      body={
        <Stack gap="md" data-testid="archive-leaves">
          {asked.filter(hasMore).map(({ shift, choices: chosen, worktrees }) => (
            <Stack key={shift.id} gap="md" data-testid="archive-choices">
              {many && <Text fw={600}><InlineText text={shift.title} /></Text>}
              <ShiftOpenWork shift={shift} questions={questions} choices={chosen} onChange={(changed) => { change(shift.id, changed); }} />
              <ShiftWorktrees projectId={projectId} found={worktrees.found} choices={chosen} onChange={(changed) => { change(shift.id, changed); }} />
            </Stack>
          ))}
          <LeftBehind shifts={shifts} asks={asked.some(hasMore)} />
          <RoomFreed projectId={projectId} asked={asked} opened={opened} />
        </Stack>
      }
    />
  );
};
