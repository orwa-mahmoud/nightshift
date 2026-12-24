import { DECISION_STATES } from "@contracts/plans";
import { type ArchiveRequest, ITEM_BECOMES, type ItemBecomes, type LeftOpen, type ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, Radio, Stack, Text } from "@mantine/core";
import { isListed, type ProjectDecision } from "@shared/decisions/answer";
import { DecisionStateBadge } from "@shared/decisions/DecisionCard";
import { DecisionView } from "@shared/decisions/DecisionView";
import { useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { InlineText } from "@shared/markdown/InlineText";
import { parseInline, plainText } from "@shared/markdown/parse";
import { isPaused, owesEvidence } from "@shared/shifts/standing";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type ChoicesByShift, DECISION_CHOICES, type DecisionChoice, isDecided, NO_CHOICES, requestOf, type ShiftChoices } from "./archive-choices";

/** One open record by its title, with the choices about it; none is made for the person. */
const ChoiceRow = <Value extends string>({ title, options, chosen, onChoose }: Readonly<{ title: string; options: readonly { readonly value: Value; readonly label: string }[]; chosen: Value | undefined; onChoose: (value: Value) => void }>) => (
  <Radio.Group
    label={<InlineText text={title} />}
    value={chosen ?? null}
    onChange={(value) => {
      const option = options.find((each) => each.value === value);
      if (option !== undefined) onChoose(option.value);
    }}
  >
    <Group gap="md" mt={6}>
      {options.map(({ value, label }) => (
        <Radio key={value} size="sm" value={value} label={label} />
      ))}
    </Group>
  </Radio.Group>
);

const ItemRow = ({ item, chosen, onChoose }: Readonly<{ item: LeftOpen; chosen: ItemBecomes | undefined; onChoose: (becomes: ItemBecomes) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const options = [
    { value: ITEM_BECOMES.drafts, label: t("archiving.toDrafts") },
    { value: ITEM_BECOMES.alreadyDone, label: t(`closings.${ITEM_BECOMES.alreadyDone}`) },
    { value: ITEM_BECOMES.notNeeded, label: t(`closings.${ITEM_BECOMES.notNeeded}`) },
  ];
  return <ChoiceRow<ItemBecomes> title={item.title} options={options} chosen={chosen} onChoose={onChoose} />;
};

/** An open decision, kept open or answered right there, as on the Decisions page. One that has no record of its own to answer can only be kept. */
const DecisionRow = ({ decision, question, chosen, onChoose }: Readonly<{ decision: LeftOpen; question: ProjectDecision | undefined; chosen: DecisionChoice | undefined; onChoose: (choice: DecisionChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (question !== undefined && question.state !== DECISION_STATES.open) {
    return (
      <Group gap="xs" justify="space-between">
        <Text size="sm" fw={500}><InlineText text={decision.title} /></Text>
        <DecisionStateBadge decision={question} />
      </Group>
    );
  }
  const answerable = question !== undefined && !isListed(question);
  const options = [
    { value: DECISION_CHOICES.keep, label: t("archiving.keep") },
    ...(answerable ? [{ value: DECISION_CHOICES.answer, label: t("archiving.answer") }] : []),
  ];
  return (
    <Stack gap="sm">
      <ChoiceRow<DecisionChoice> title={decision.title} options={options} chosen={chosen} onChoose={onChoose} />
      {answerable && chosen === DECISION_CHOICES.answer && (
        <Paper withBorder radius="md" p="sm">
          {/* The answer is read again once it is given, and the row then shows it. */}
          <DecisionView decision={question} onAnswered={() => undefined} />
        </Paper>
      )}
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

/** What archiving `shifts` leaves behind beside what is chosen: the findings that go to the project, the evidence nobody added, or one line when nothing is open. */
const LeftBehind = ({ shifts }: Readonly<{ shifts: readonly ShiftSummary[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const unknown = shifts.some(({ leaves }) => leaves === null);
  const findings = shifts.reduce((sum, { leaves }) => sum + (leaves?.findings ?? 0), 0);
  const lacking = shifts.reduce((sum, { evidenceMissing }) => sum + (evidenceMissing?.length ?? 0), 0);
  const nothing = !unknown && findings === 0 && !shifts.some(hasChoices);
  return (
    <>
      {unknown && <Text size="sm">{t("archiving.unknown")}</Text>}
      {nothing && <Text size="sm">{t(shifts.length > 1 ? "archiving.nothingOpenMany" : "archiving.nothingOpen")}</Text>}
      {findings > 0 && <Text size="sm">{t("archiving.findings", { number: findings })}</Text>}
      {lacking > 0 && <Text size="sm">{t("evidenceMissing.count", { number: lacking })}</Text>}
      {shifts.some((shift) => isPaused(shift) || owesEvidence(shift)) && <Text size="sm">{t("archiving.after")}</Text>}
    </>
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

/** Asks before `shifts` move to the Archive: what becomes of each item and decision they leave open. Nothing moves until each has a choice. */
export const ArchiveDialog = ({ projectId, opened, shifts, onClose, onConfirm }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [choices, setChoices] = useState<ChoicesByShift>({});
  const choicesOf = ({ id }: ShiftSummary): ShiftChoices => choices[id] ?? NO_CHOICES;
  const questions = useProjectQuestions(projectId, opened && shifts.some(({ leaves }) => leaves !== null && leaves.decisions.length > 0));
  const isAnswered = (id: string): boolean => questions.some((question) => question.id === id && question.state !== DECISION_STATES.open);
  const ready = shifts.every((shift) => isDecided(shift, choicesOf(shift), isAnswered));
  const [only] = shifts;
  const many = shifts.length > 1;
  return (
    <ConfirmDialog
      opened={opened}
      size={shifts.some(hasChoices) ? "lg" : undefined}
      title={!many && only !== undefined ? t("archiving.title", { title: plainText(parseInline(only.title)) }) : t("archiving.titleMany", { number: shifts.length })}
      action={t("archiving.label")}
      ready={ready}
      onClose={onClose}
      onConfirm={() => { onConfirm(Object.fromEntries(shifts.map((shift) => [shift.id, requestOf(shift, choicesOf(shift))]))); }}
      body={
        <Stack gap="md" data-testid="archive-leaves">
          {shifts.filter(hasChoices).map((shift) => (
            <Stack key={shift.id} gap="md" data-testid="archive-choices">
              {many && <Text fw={600}><InlineText text={shift.title} /></Text>}
              <ShiftOpenWork shift={shift} questions={questions} choices={choicesOf(shift)} onChange={(changed) => { setChoices((now) => ({ ...now, [shift.id]: changed })); }} />
            </Stack>
          ))}
          <LeftBehind shifts={shifts} />
          {!ready && <Text size="sm" c="dimmed">{t("archiving.chooseFirst")}</Text>}
        </Stack>
      }
    />
  );
};
