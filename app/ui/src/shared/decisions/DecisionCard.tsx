import { ANSWER_ACTION } from "@contracts/delegation";
import type { LabelsResponse } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Badge, Button, Group, Menu, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowsMaximize, IconCheck, IconClockPause, IconDots, IconEyeOff, IconGavel, IconListCheck, IconX } from "@tabler/icons-react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useActionClick } from "../catalog/use-action-click";
import { useFormat } from "../format";
import { InlineRuns, InlineText } from "../markdown/InlineText";
import { CardTitle } from "../table/CardTitle";
import surfaces from "../ui/surfaces.module.css";
import classes from "./decision-card.module.css";
import { useWho } from "../who";
import { ANSWER_COLOURS, type Answer, beganKey, isListed, itemWords, type ProjectDecision, STATE_COLOURS } from "./answer";
import { DecidedBy } from "./DecidedBy";
import { DecisionLabels } from "./DecisionLabels";
import { askedStart, decisionTitle, defaultOf } from "./DecisionView";
import { wentTo } from "./went-to";

/** The answers a card sends in one click; a rejection asks why and a follow-up names a plan, so both open the decision. */
type QuickAnswer = Extract<Answer, "approve" | "later" | "ignore">;

/** Opens a decision to read and answer, on the answer already chosen when there is one. */
export type OpensDecision = (decision: ProjectDecision, answer?: Answer) => void;

/** The answers an open decision takes where it is shown, on its card and, on one line, in its row; nothing for an answered one, or one without a file. */
export const QuickAnswers = ({ decision, onOpen, oneLine = false }: Readonly<{ decision: ProjectDecision; onOpen: OpensDecision; oneLine?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { send, pending, sent, problem } = useActionClick(ANSWER_ACTION);
  const answer = (given: QuickAnswer) => { send({ projectId: decision.projectId, decisionId: decision.id, answer: given, note: "", plan: "" }); };
  if (decision.state !== DECISION_STATES.open || isListed(decision)) return null;
  return (
    <Stack gap={4}>
      <Group gap={6} wrap={oneLine ? "nowrap" : "wrap"} className={classes.answers} onClick={(event) => { event.stopPropagation(); }}>
        <Button
          size="xs"
          px="xs"
          color={ANSWER_COLOURS.approve}
          leftSection={<IconCheck size={14} />}
          loading={pending && sent?.answer === "approve"}
          disabled={pending}
          onClick={() => { answer("approve"); }}
        >
          {t("quick.approve")}
        </Button>
        <Tooltip label={t("quick.rejectHint")} openDelay={300}>
          <Button size="xs" px="xs" variant="light" color={ANSWER_COLOURS.reject} leftSection={<IconX size={14} />} disabled={pending} onClick={() => { onOpen(decision, "reject"); }}>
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
            loading={pending && sent?.answer === "later"}
            disabled={pending}
            onClick={() => { answer("later"); }}
          >
            {t("quick.later")}
          </Button>
        </Tooltip>
        <Menu position="bottom-start" width={260} withinPortal>
          <Tooltip label={t("quick.more")} openDelay={300}>
            <Menu.Target>
              <ActionIcon variant="default" size={30} radius="md" aria-label={t("quick.more")} disabled={pending}>
                <IconDots size={16} />
              </ActionIcon>
            </Menu.Target>
          </Tooltip>
          <Menu.Dropdown>
            <Menu.Item leftSection={<IconListCheck size={16} />} onClick={() => { onOpen(decision, "follow-up"); }}>
              <Text size="sm" fw={500}>{t("answer.follow-up")}</Text>
              <Text size="xs" c="dimmed">{t("answer.hints.follow-up")}</Text>
            </Menu.Item>
            <Menu.Item leftSection={<IconEyeOff size={16} />} onClick={() => { answer("ignore"); }}>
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
 * `about` says where it came from in the words of a list that is already about one shift. `movedTo` is
 * the link to an open decision that moved to its project: it is answered there, so the card gives the
 * way to it and takes no answer. It is drawn again only when something it was given changed.
 */
export const DecisionCard = memo(function DecisionCard({
  decision,
  labels,
  showProject,
  about,
  movedTo,
  onFull,
  onOpen,
}: Readonly<{ decision: ProjectDecision; labels: LabelsResponse; showProject: boolean; about?: string | undefined; movedTo?: string | undefined; onFull: (decision: ProjectDecision) => void; onOpen: OpensDecision }>) {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const who = useWho();
  const applied = defaultOf(decision.text);
  const asked = askedStart(decision.text);
  const open = decision.state === DECISION_STATES.open;
  const went = wentTo(decision);
  const answeredOn = decision.answeredAt === "" ? t("card.answeredUnknown") : t("card.answeredOn", { when: format.dateTime(decision.answeredAt) });
  const times = [
    decision.created === "" ? "" : t(beganKey(decision), { when: format.dateTime(decision.created) }),
    open || (decision.made === true && decision.answeredAt === decision.created) ? "" : answeredOn,
    open || decision.by === "" || (decision.decidedBy ?? "") !== "" ? "" : t("card.answeredBy", { who: who(decision) }),
  ].filter((part) => part !== "");
  return (
    <Stack gap="xs" data-testid="decision-card" data-state={decision.state}>
      <Group gap={8} wrap="nowrap" align="flex-start" justify="space-between">
        <Group gap={8} wrap="nowrap" align="flex-start" style={{ flex: 1, minWidth: 0 }}>
          <IconGavel size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />
          {/* A long question shows its first lines; the whole of it is one press away, in the decision. */}
          <CardTitle fw={600} lineClamp={4}>
            <InlineText text={decision.title} />
          </CardTitle>
        </Group>
        <Group gap={2} wrap="nowrap" style={{ flex: "none" }}>
          {movedTo === undefined && <DecisionStateBadge decision={decision} />}
          <FullView decision={decision} onFull={onFull} />
        </Group>
      </Group>
      <DecisionLabels decision={decision} labels={labels} />
      <Text size="xs" c="dimmed" lineClamp={2}>
        <bdi>{about ?? [showProject ? decision.projectName : "", decision.shift, itemWords(decision)].filter((part) => part !== "").join(" · ")}</bdi>
      </Text>
      {/* Enough of the question to answer from the card, when no default says it in one line. */}
      {applied === null && asked !== "" && (
        <Text size="sm" lineClamp={3} dir="auto" className={surfaces.ownWords} data-testid="decision-asked">
          {asked}
        </Text>
      )}
      {applied !== null && (
        <Text size="sm" lineClamp={3} data-testid="decision-default">
          <Text span fw={600}>{t("card.default")}</Text> <InlineRuns inline={applied} />
        </Text>
      )}
      {times.length > 0 && <Text size="xs" c="dimmed">{times.join(" · ")}</Text>}
      <DecidedBy decision={decision} />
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
      {movedTo === undefined ? (
        <QuickAnswers decision={decision} onOpen={onOpen} />
      ) : (
        <Anchor component={Link} to={movedTo} size="sm" fw={600} onClick={(event) => { event.stopPropagation(); }} data-testid="decision-moved">
          {t("card.moved")}
        </Anchor>
      )}
    </Stack>
  );
});
