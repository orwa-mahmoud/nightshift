import type { Receipt } from "@contracts/catalog";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import type { LabelsResponse } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Badge, Button, Group, Menu, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowsMaximize, IconCheck, IconClockPause, IconDots, IconEyeOff, IconGavel, IconListCheck, IconX } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { reportError } from "../api/report-error";
import { clickCall, useCatalog } from "../catalog/context";
import { useReceiptProblem } from "../catalog/receipt-problem";
import { useFormat } from "../format";
import { Inlines } from "../markdown/Blocks";
import { parseInline } from "../markdown/parse";
import { CardTitle } from "../table/CardTitle";
import surfaces from "../ui/surfaces.module.css";
import { useWho } from "../who";
import { ANSWER_COLOURS, type Answer, isListed, itemWords, type ProjectDecision, STATE_COLOURS } from "./answer";
import { DecisionLabels } from "./DecisionLabels";
import { askedStart, decisionTitle, defaultOf } from "./DecisionView";
import { wentTo } from "./went-to";

/** The answers a card sends in one click; a rejection asks why and a follow-up names a plan, so both open the decision. */
type QuickAnswer = Extract<Answer, "approve" | "later" | "ignore">;

/** What went wrong with a one-click answer: it failed to go, or the catalog refused it; null while nothing did. */
const answeringProblem = (error: Error | null, receipt: Receipt | undefined, problemOf: (receipt: Receipt) => string, failed: string): string | null => {
  if (error !== null) return failed;
  return receipt !== undefined && receipt.status !== RECEIPT_STATUSES.executed ? problemOf(receipt) : null;
};

/** Opens a decision to read and answer, on the answer already chosen when there is one. */
export type OpensDecision = (decision: ProjectDecision, answer?: Answer) => void;

/** The answers an open decision takes where it is shown, on its card and, on one line, in its row; nothing for an answered one, or one without a file. */
export const QuickAnswers = ({ decision, onOpen, oneLine = false }: Readonly<{ decision: ProjectDecision; onOpen: OpensDecision; oneLine?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const answering = useMutation({
    mutationFn: (answer: QuickAnswer) => catalog.execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note: "", plan: "" })),
    onError: (error) => { reportError(error, "decision.answer"); },
  });
  const problem = answeringProblem(answering.error, answering.data, problemOf, tCommon("errors.internal"));
  if (decision.state !== DECISION_STATES.open || isListed(decision)) return null;
  return (
    <Stack gap={4}>
      <Group gap={6} wrap={oneLine ? "nowrap" : "wrap"} onClick={(event) => { event.stopPropagation(); }}>
        <Button
          size="xs"
          px="xs"
          color={ANSWER_COLOURS.approve}
          leftSection={<IconCheck size={14} />}
          loading={answering.isPending && answering.variables === "approve"}
          disabled={answering.isPending}
          onClick={() => { answering.mutate("approve"); }}
        >
          {t("quick.approve")}
        </Button>
        <Tooltip label={t("quick.rejectHint")} openDelay={300}>
          <Button size="xs" px="xs" variant="light" color={ANSWER_COLOURS.reject} leftSection={<IconX size={14} />} disabled={answering.isPending} onClick={() => { onOpen(decision, "reject"); }}>
            {t("quick.reject")}
          </Button>
        </Tooltip>
        <Tooltip label={t("answer.hints.later")} openDelay={300}>
          <Button
            size="xs"
            px="xs"
            variant="light"
            color={ANSWER_COLOURS.later}
            leftSection={<IconClockPause size={14} />}
            loading={answering.isPending && answering.variables === "later"}
            disabled={answering.isPending}
            onClick={() => { answering.mutate("later"); }}
          >
            {t("quick.later")}
          </Button>
        </Tooltip>
        <Menu position="bottom-start" width={260} withinPortal>
          <Menu.Target>
            <Tooltip label={t("quick.more")} openDelay={300}>
              <ActionIcon variant="default" size={30} radius="md" aria-label={t("quick.more")} disabled={answering.isPending}>
                <IconDots size={16} />
              </ActionIcon>
            </Tooltip>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item leftSection={<IconListCheck size={16} />} onClick={() => { onOpen(decision, "follow-up"); }}>
              <Text size="sm" fw={500}>{t("answer.follow-up")}</Text>
              <Text size="xs" c="dimmed">{t("answer.hints.follow-up")}</Text>
            </Menu.Item>
            <Menu.Item leftSection={<IconEyeOff size={16} />} onClick={() => { answering.mutate("ignore"); }}>
              <Text size="sm" fw={500}>{t("answer.ignore")}</Text>
              <Text size="xs" c="dimmed">{t("answer.hints.ignore")}</Text>
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
      </Group>
      {problem !== null && <Text size="xs" c="red" role="alert">{problem}</Text>}
    </Stack>
  );
};

/** Opens a decision filling the screen. */
export const FullView = ({ decision, onFull }: Readonly<{ decision: ProjectDecision; onFull: (decision: ProjectDecision) => void }>) => {
  const { t } = useTranslation();
  return (
    <Tooltip label={t("record.full")}>
      <ActionIcon variant="subtle" size="sm" aria-label={`${t("record.full")}: ${decisionTitle(decision)}`} onClick={(event) => { event.stopPropagation(); onFull(decision); }}>
        <IconArrowsMaximize size={14} />
      </ActionIcon>
    </Tooltip>
  );
};

/** The state a decision stands in, as a badge. */
export const DecisionStateBadge = ({ decision }: Readonly<{ decision: ProjectDecision }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  return (
    <Badge color={STATE_COLOURS[decision.state]} data-testid="decision-state">
      {t(`state.${decision.state}`)}
    </Badge>
  );
};

/**
 * One decision's card, wherever decisions are listed: its state, its labels, where it came from, the
 * default it applies, when it was parked and answered, and for an open one the answers a click gives.
 * `about` says where it came from in the words of a list that is already about one shift.
 */
export const DecisionCard = ({
  decision,
  labels,
  showProject,
  about,
  onFull,
  onOpen,
}: Readonly<{ decision: ProjectDecision; labels: LabelsResponse; showProject: boolean; about?: string | undefined; onFull: (decision: ProjectDecision) => void; onOpen: OpensDecision }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const who = useWho();
  const applied = defaultOf(decision.text);
  const asked = askedStart(decision.text);
  const open = decision.state === DECISION_STATES.open;
  const went = wentTo(decision);
  const answeredOn = decision.answeredAt === "" ? t("card.answeredUnknown") : t("card.answeredOn", { when: format.dateTime(decision.answeredAt) });
  const times = [
    decision.created === "" ? "" : t("card.parkedOn", { when: format.dateTime(decision.created) }),
    open ? "" : answeredOn,
    open || decision.by === "" ? "" : t("card.answeredBy", { who: who(decision) }),
  ].filter((part) => part !== "");
  return (
    <Stack gap="xs" data-testid="decision-card" data-state={decision.state}>
      <Group gap={8} wrap="nowrap" align="flex-start" justify="space-between">
        <Group gap={8} wrap="nowrap" align="flex-start" style={{ flex: 1, minWidth: 0 }}>
          <IconGavel size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />
          {/* A long question shows its first lines; the whole of it is one press away, in the decision. */}
          <CardTitle fw={600} lineClamp={4}>
            <Inlines inline={parseInline(decision.title)} />
          </CardTitle>
        </Group>
        <Group gap={2} wrap="nowrap" style={{ flex: "none" }}>
          <DecisionStateBadge decision={decision} />
          <FullView decision={decision} onFull={onFull} />
        </Group>
      </Group>
      <DecisionLabels decision={decision} labels={labels} />
      <Text size="xs" c="dimmed" lineClamp={2}>
        {about ?? [showProject ? decision.projectName : "", decision.shift, itemWords(decision)].filter((part) => part !== "").join(" · ")}
      </Text>
      {/* Enough of the question to answer from the card, when no default says it in one line. */}
      {applied === null && asked !== "" && (
        <Text size="sm" lineClamp={3} dir="auto" className={surfaces.ownWords} data-testid="decision-asked">
          {asked}
        </Text>
      )}
      {applied !== null && (
        <Text size="sm" lineClamp={3} data-testid="decision-default">
          <Text span fw={600}>{t("card.default")}</Text> <bdi><Inlines inline={applied} /></bdi>
        </Text>
      )}
      {times.length > 0 && <Text size="xs" c="dimmed">{times.join(" · ")}</Text>}
      {went !== null && (
        <Text size="sm" lineClamp={2}>
          <Text span c="dimmed">{t(`card.went.${went.kind}`)}</Text>{" "}
          <Anchor component={Link} to={went.link} onClick={(event) => { event.stopPropagation(); }}>
            <bdi>{went.title}</bdi>
          </Anchor>
        </Text>
      )}
      {decision.answer !== "" && (
        <Text size="sm" lineClamp={2} dir="auto" className={surfaces.ownWords} data-testid="decision-answer-text">
          {decision.answer}
        </Text>
      )}
      <QuickAnswers decision={decision} onOpen={onOpen} />
    </Stack>
  );
};
