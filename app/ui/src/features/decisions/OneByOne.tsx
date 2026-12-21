import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Paper, Progress, Stack, Text, Title } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { decisionKey, NEW_ANSWER, type ProjectDecision, STATE_COLOURS } from "@shared/decisions/answer";
import { DecisionView, decisionTitle } from "@shared/decisions/DecisionView";
import { type WentTo, wentTo } from "@shared/decisions/went-to";
import { type RecordEntry, RecordReader } from "@shared/records/RecordReader";
import { StateView } from "@shared/ui/StateView";
import { IconCheck, IconClockPause } from "@tabler/icons-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { WALK_ACTIONS } from "./DecisionActions";
import classes from "./one-by-one.module.css";
import { decisionsPath, ONE_BY_ONE } from "./paths";
import type { useDecisionsOf } from "./queries";
import { outcomesOf } from "./told";
import { formOf, keepWalk, leftIn, movedTo, queueOf, useWalk, type Walk } from "./walk";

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
          <Button component={Link} to={decisionsPath(walk.projectId)} variant="default">
            {t("walk.list")}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
};

/** How far the walk is, what the last answer came to, and doing the rest later: what stands above the decision on the screen. */
const Above = ({ walk, decisions }: Readonly<{ walk: Walk; decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const later = useActionClick(WALK_ACTIONS.restLater);
  const [asking, setAsking] = useState(false);
  const queue = queueOf(walk, decisions);
  const left = leftIn(walk, decisions).length;
  const last = queue.find((candidate) => decisionKey(candidate) === walk.last);
  return (
    <Stack gap="sm">
      <Group gap="sm" wrap="nowrap">
        <Progress value={((queue.length - left) / Math.max(1, queue.length)) * PERCENT} style={{ flex: 1 }} aria-label={t("walk.left", { number: left })} />
        <Text size="sm" c="dimmed" style={{ whiteSpace: "nowrap" }} data-testid="one-by-one-left">
          {t("walk.left", { number: left })}
        </Text>
        {!asking && (
          <Button size="xs" variant="light" color={STATE_COLOURS.later} leftSection={<IconClockPause size={14} />} disabled={left === 0} onClick={() => { setAsking(true); }}>
            {t("walk.rest")}
          </Button>
        )}
      </Group>
      {asking && (
        <Group gap="xs" justify="flex-end">
          <Text size="sm">{t("walk.restAsk", { number: left })}</Text>
          <Button size="xs" variant="default" disabled={later.pending} onClick={() => { setAsking(false); }}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" color={STATE_COLOURS.later} loading={later.pending} onClick={() => { later.send({ projectId: walk.projectId }); }}>
            {t("walk.restDo", { number: left })}
          </Button>
        </Group>
      )}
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
      {later.problem !== null && <StateView state={{ kind: "failed", message: later.problem }} />}
    </Stack>
  );
};

/** The key of the page after the last decision, which says what they came to. */
const SUMMARY = "summary";

/**
 * The open decisions of a list one after another, filling the screen, for a person alone or beside a
 * conversation that reads them out and fills in what is said. The arrows go back and forward,
 * answering one opens the next, and after the last comes what they came to. Opened by its address,
 * it goes on at the first one still open.
 */
export const OneByOne = ({ projectId, found }: Readonly<{ projectId: string; found: Pick<ReturnType<typeof useDecisionsOf>, "decisions" | "isPending" | "hasData"> }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const [search, setSearch] = useSearchParams();
  const opened = search.has(ONE_BY_ONE) && found.hasData && !found.isPending;
  const walk = useWalk();
  const mine = walk?.projectId === projectId ? walk : null;
  const start = useActionClick(WALK_ACTIONS.start);
  const { send } = start;
  useEffect(() => {
    if (opened && mine === null) send({ projectId });
  }, [opened, mine === null, projectId, send]);
  const { decisions } = found;
  const queue = mine === null ? [] : queueOf(mine, decisions);
  const at = queue.findIndex((decision) => decisionKey(decision) === mine?.at);
  const end = () => {
    if (mine !== null) return <Summary walk={mine} decisions={decisions} />;
    return start.problem === null ? <StateView state={{ kind: "empty", message: t("empty") }} /> : <StateView state={{ kind: "failed", message: start.problem }} />;
  };
  const entries: readonly RecordEntry[] = [
    ...queue.map((decision): RecordEntry => {
      const key = decisionKey(decision);
      return {
        key,
        title: decisionTitle(decision),
        filePath: null,
        render: () => <DecisionView decision={decision} onAnswered={() => undefined} form={{ fields: mine === null ? NEW_ANSWER : formOf(mine, key), onChange: (fields) => { if (mine !== null) keepWalk({ ...mine, forms: { ...mine.forms, [key]: fields } }); } }} />,
      };
    }),
    { key: SUMMARY, title: t("walk.title"), filePath: null, render: end },
  ];
  const openKeyOf = (): string | null => {
    if (!opened) return null;
    return at < 0 ? SUMMARY : (mine?.at ?? SUMMARY);
  };
  const onOpen = (key: string | null): void => {
    if (key === null) {
      setSearch((current) => { current.delete(ONE_BY_ONE); return current; }, { replace: true });
    } else if (mine !== null) {
      keepWalk(movedTo(mine, key === SUMMARY ? null : key));
    }
  };
  return (
    <RecordReader
      projectId={null}
      entries={entries}
      openKey={openKeyOf()}
      onOpen={onOpen}
      above={mine === null || at < 0 ? undefined : <Above walk={mine} decisions={decisions} />}
      place={at < 0 ? "" : t("walk.place", { at: at + 1, of: queue.length })}
    />
  );
};
