import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Paper, Progress, Stack, Text, Title } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { type AnswerFields, decisionKey, type ProjectDecision, STATE_COLOURS } from "@shared/decisions/answer";
import { DecisionView, decisionTitle } from "@shared/decisions/DecisionView";
import { type WentTo, wentTo } from "@shared/decisions/went-to";
import { projectTabPath } from "@shared/project-tabs";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconArrowBack, IconArrowForward, IconCheck, IconClockPause, IconPlayerSkipForward, IconPlayerStop } from "@tabler/icons-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { WALK_ACTIONS } from "./DecisionActions";
import classes from "./one-by-one.module.css";
import { DECISIONS_PAGE_PATHS, ONE_BY_ONE_PROJECT } from "./paths";
import { EVERY_DECISION_QUERY, useDecisionsOf } from "./queries";
import { outcomesOf } from "./told";
import { formOf, keepWalk, leftIn, queueOf, type Step, useWalk, type Walk } from "./walk";

const PERCENT = 100;

/** A decision's state and name, with the plan or the draft that took it up. */
const Came = ({ decision, to }: Readonly<{ decision: ProjectDecision; to: WentTo | null }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const title = decisionTitle(decision);
  return (
    <Group gap="xs" wrap="nowrap" align="flex-start" className={classes.came}>
      <Badge variant="light" color={STATE_COLOURS[decision.state]} style={{ flex: "none" }}>
        {t(`state.${decision.state}`)}
      </Badge>
      <Stack gap={0} miw={0}>
        {to?.title !== title && (
          <Text size="sm" lineClamp={2}>
            <bdi>{title}</bdi>
          </Text>
        )}
        {to !== null && (
          <Anchor component={Link} to={to.link} size="sm">
            <bdi>{to.title}</bdi>
          </Anchor>
        )}
        {to === null && decision.answer !== "" && (
          <Text size="xs" c="dimmed" lineClamp={2}>
            <bdi>{decision.answer}</bdi>
          </Text>
        )}
      </Stack>
    </Group>
  );
};

const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap="xs">
    <Title order={3} size="h5">
      {title}
    </Title>
    {children}
  </Stack>
);

/** What going through them came to, each decision by its name, and the way on. */
const Summary = ({ walk, decisions }: Readonly<{ walk: Walk; decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const start = useActionClick(WALK_ACTIONS.start);
  const came = outcomesOf(walk, decisions);
  const plans = [...new Map(came.plans.map(({ to }) => [to.link, to])).values()];
  return (
    <Paper p="lg" radius="lg" withBorder data-testid="one-by-one-summary">
      <Stack gap="lg">
        <Title order={2} size="h4">
          {t(came.open.length === 0 ? "walk.allDone" : "walk.stopped", { number: came.open.length })}
        </Title>
        {came.decided.length > 0 && <Part title={t("walk.decided")}>{came.decided.map((decision) => <Came key={decisionKey(decision)} decision={decision} to={null} />)}</Part>}
        {came.plans.length > 0 && <Part title={t("walk.joined")}>{came.plans.map(({ decision, to }) => <Came key={decisionKey(decision)} decision={decision} to={to} />)}</Part>}
        {came.drafts.length > 0 && <Part title={t("walk.drafted")}>{came.drafts.map(({ decision, to }) => <Came key={decisionKey(decision)} decision={decision} to={to} />)}</Part>}
        {came.open.length > 0 && <Part title={t("walk.open")}>{came.open.map((decision) => <Came key={decisionKey(decision)} decision={decision} to={null} />)}</Part>}
        {start.problem !== null && <StateView state={{ kind: "failed", message: start.problem }} />}
        <Group gap="xs">
          {came.open.length > 0 && (
            <Button loading={start.pending} onClick={() => { start.send({ projectId: walk.projectId }); }}>
              {t("walk.goOn")}
            </Button>
          )}
          {plans.map((plan) => (
            <Button key={plan.link} component={Link} to={plan.link} variant={came.open.length > 0 ? "default" : "filled"}>
              {t("walk.openPlan", { name: plan.title })}
            </Button>
          ))}
          <Button component={Link} to={walk.projectId === "" ? DECISIONS_PAGE_PATHS.all : projectTabPath(walk.projectId, "decisions")} variant="default">
            {t("walk.list")}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
};

/** The decision the walk is at, what the last answer came to, and the steps on from it. */
const Current = ({ walk, decision, decisions }: Readonly<{ walk: Walk; decision: ProjectDecision; decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const step = useActionClick(WALK_ACTIONS.step);
  const later = useActionClick(WALK_ACTIONS.restLater);
  const [asking, setAsking] = useState(false);
  const queue = queueOf(walk, decisions);
  const left = leftIn(walk, decisions).length;
  const at = queue.indexOf(decision);
  const last = queue.find((candidate) => decisionKey(candidate) === walk.last);
  const key = decisionKey(decision);
  const open = decision.state === DECISION_STATES.open;
  const busy = step.pending || later.pending;
  const go = (to: Step) => { step.send({ to }); };
  const fill = (fields: AnswerFields) => { keepWalk({ ...walk, forms: { ...walk.forms, [key]: fields } }); };
  const problem = step.problem ?? later.problem;
  return (
    <Stack gap="md">
      <Group gap="sm" wrap="nowrap">
        <Text size="sm" fw={600} style={{ whiteSpace: "nowrap" }} data-testid="one-by-one-place">
          {t("walk.place", { at: at + 1, of: queue.length })}
        </Text>
        <Progress value={((queue.length - left) / queue.length) * PERCENT} style={{ flex: 1 }} aria-label={t("walk.left", { number: left })} />
        <Text size="sm" c="dimmed" style={{ whiteSpace: "nowrap" }}>
          {t("walk.left", { number: left })}
        </Text>
      </Group>
      <Group justify="space-between" gap="xs">
        <Group gap="xs">
          <Button size="sm" variant="default" leftSection={<IconArrowBack size={16} className={classes.way} />} disabled={busy || at === 0} onClick={() => { go("back"); }}>
            {t("walk.back")}
          </Button>
          {open ? (
            <Button size="sm" variant="default" leftSection={<IconPlayerSkipForward size={16} className={classes.way} />} disabled={busy} onClick={() => { go("skip"); }}>
              {t("walk.skip")}
            </Button>
          ) : (
            <Button size="sm" leftSection={<IconArrowForward size={16} className={classes.way} />} disabled={busy} onClick={() => { go("next"); }}>
              {t("walk.next")}
            </Button>
          )}
        </Group>
        <Group gap="xs">
          {asking ? (
            <>
              <Text size="sm">{t("walk.restAsk", { number: left })}</Text>
              <Button size="sm" variant="default" disabled={later.pending} onClick={() => { setAsking(false); }}>
                {tCommon("actions.cancel")}
              </Button>
              <Button size="sm" color={STATE_COLOURS.later} loading={later.pending} onClick={() => { later.send({ projectId: walk.projectId }); }}>
                {t("walk.restDo", { number: left })}
              </Button>
            </>
          ) : (
            <>
              <Button size="sm" variant="light" color={STATE_COLOURS.later} leftSection={<IconClockPause size={16} />} disabled={busy || left === 0} onClick={() => { setAsking(true); }}>
                {t("walk.rest")}
              </Button>
              <Button size="sm" variant="subtle" color="gray" leftSection={<IconPlayerStop size={16} />} disabled={busy} onClick={() => { go("stop"); }}>
                {t("walk.stop")}
              </Button>
            </>
          )}
        </Group>
      </Group>
      <div aria-live="polite">
        {last !== undefined && (
          <Paper key={walk.last} className={classes.saved} px="md" py="xs" radius="md" data-testid="one-by-one-saved">
            <Group gap="xs" wrap="nowrap" align="flex-start">
              <IconCheck size={18} className={classes.tick} aria-hidden />
              <Came decision={last} to={wentTo(last)} />
            </Group>
          </Paper>
        )}
      </div>
      <Paper key={key} p="lg" radius="lg" withBorder className={classes.card}>
        <DecisionView decision={decision} onAnswered={() => undefined} form={{ fields: formOf(walk, key), onChange: fill }} />
      </Paper>
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};

/**
 * The open decisions one after another, for a person alone or beside a conversation that reads them
 * out and fills in what is said. Opened by its address, it goes on at the first one still open.
 */
export const OneByOnePage = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const projectId = useSearchParams()[0].get(ONE_BY_ONE_PROJECT) ?? "";
  const projects = useProjects();
  const found = useDecisionsOf(projectId === "" ? undefined : projectId, EVERY_DECISION_QUERY);
  const walk = useWalk();
  const start = useActionClick(WALK_ACTIONS.start);
  const mine = walk?.projectId === projectId ? walk : null;
  const { send } = start;
  useEffect(() => {
    if (mine === null) send({ projectId });
  }, [mine === null, projectId, send]);
  const decision = mine === null ? undefined : found.decisions.find((candidate) => decisionKey(candidate) === mine.at);
  const trail = projectId === "" ? [{ label: t("table"), to: DECISIONS_PAGE_PATHS.all }] : [{ label: projectById(projects.data, projectId)?.name ?? "", to: projectTabPath(projectId, "decisions") }];
  const shown = () => {
    if (mine === null) return start.problem === null ? <StateView state={{ kind: "empty", message: t("empty") }} /> : <StateView state={{ kind: "failed", message: start.problem }} />;
    return decision === undefined ? <Summary walk={mine} decisions={found.decisions} /> : <Current walk={mine} decision={decision} decisions={found.decisions} />;
  };
  return (
    <div className={classes.page}>
      <PageHeading name={t("walk.title")} trail={trail} />
      <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
        {shown()}
      </QueryState>
    </div>
  );
};
