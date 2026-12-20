import { SESSION_PURPOSES } from "@contracts/chat";
import type { Plan, PlanOrder, PlanWork } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useProjectSession } from "@shared/chat/use-project-session";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { IconArrowsSplit2, IconHelpCircle, IconHourglass, IconListNumbers, IconSparkles, type Icon } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./PlanActions";
import { TeamSettings } from "./TeamSettings";
import { useSeatName } from "@shared/agents/use-seat-name";

interface OrderLine {
  readonly key: string;
  readonly icon: Icon;
  readonly label: string;
  readonly items: readonly number[];
  readonly why: string;
}

const isText = (value: string | undefined): value is string => value !== undefined;

/** A plan's order as lines to read: what can run at once, what goes in turn, what waits, and what does not say enough. */
const useOrderLines = (order: PlanOrder): readonly OrderLine[] => {
  const { t } = useTranslation(NAMESPACES.plans);
  const sharedBy = (group: readonly number[]) => [...new Set(order.items.filter((item) => group.includes(item.number)).flatMap((item) => item.shares.filter((share) => group.includes(share.with)).flatMap((share) => share.files)))];
  return [
    ...(order.together.length < 2 ? [] : [{ key: "together", icon: IconArrowsSplit2, label: t("order.together.label"), items: order.together, why: t("order.together.why") }]),
    ...order.inTurn.map((group) => ({ key: `turn-${group.join("-")}`, icon: IconListNumbers, label: t("order.inTurn.label"), items: group, why: t("order.inTurn.why", { files: sharedBy(group).join(", ") }) })),
    ...order.waiting.map((number) => ({ key: `wait-${String(number)}`, icon: IconHourglass, label: t("order.waiting.label"), items: [number], why: t("order.waiting.why", { items: (order.items.find((item) => item.number === number)?.waitsFor ?? []).join(", ") }) })),
    ...(order.unclear.length === 0 ? [] : [{ key: "unclear", icon: IconHelpCircle, label: t("order.unclear.label"), items: order.unclear, why: t("order.unclear.why") }]),
  ];
};

const Order = ({ order }: Readonly<{ order: PlanOrder }>) => {
  const lines = useOrderLines(order);
  if (lines.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="plan-order">
      {lines.map((line) => (
        <Group key={line.key} gap="sm" wrap="nowrap" align="flex-start" data-testid="order-line" data-order={line.key}>
          <line.icon size={18} style={{ flex: "none", marginTop: 2 }} color="var(--mantine-color-dimmed)" aria-hidden />
          <Text size="sm">
            <Text span fw={500}>
              {line.label}: {line.items.join(", ")}.
            </Text>{" "}
            <Text span c="dimmed">
              {line.why}
            </Text>
          </Text>
        </Group>
      ))}
    </Stack>
  );
};

/** How the items each model built went on this project, for the models with enough of them to judge by. */
const History = ({ projectId, history }: Readonly<{ projectId: string; history: PlanWork["history"] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const nameOf = useSeatName(projectId);
  const known = history.filter((each) => each.enough);
  return (
    <Stack gap={2} data-testid="plan-history">
      <Text size="sm" fw={500}>
        {t("earlier.label")}
      </Text>
      {known.length === 0 && (
        <Text size="xs" c="dimmed">
          {t("earlier.none")}
        </Text>
      )}
      {known.map((each) => (
        <Text key={nameOf(each.seat)} size="xs" c="dimmed">
          {[`${nameOf(each.seat)}: ${t("earlier.done", { done: format.number(each.done), items: format.number(each.items) })}`, t("earlier.sentBack", { count: each.sentBack }), each.seconds === null ? undefined : t("earlier.usually", { time: format.duration(each.seconds) })].filter(isText).join(" · ")}
        </Text>
      ))}
    </Stack>
  );
};

/**
 * Who works on what: the main agent and its helpers, what can run at the same time and why, and an
 * agent's suggestion of a model for each item. Nothing suggested reaches the plan until it is taken.
 */
export const WhoWorks = ({ projectId, plan, work, coordinatorChoices, builderChoices }: Readonly<{ projectId: string; plan: Plan; work: PlanWork; coordinatorChoices: readonly ModelChoice[]; builderChoices: readonly ModelChoice[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("suggest.needsAgent"), { plugin: false });
  const taking = useActionClick(PLAN_ACTIONS.accept);
  const ignoring = useActionClick(PLAN_ACTIONS.ignore);
  const named = { projectId, planKey: plan.key };
  const waiting = work.suggestions.length > 0;
  const problem = failure ?? taking.problem ?? ignoring.problem;
  return (
    <Stack gap="lg" data-testid="who-works">
      <TeamSettings projectId={projectId} planKey={plan.key} team={plan.team} coordinatorChoices={coordinatorChoices} builderChoices={builderChoices} />
      <Order order={work.order} />
      <History projectId={projectId} history={work.history} />
      <Group gap="xs">
        <Button size="xs" variant="light" leftSection={<IconSparkles size={14} />} loading={start.isPending} disabled={plan.items.length === 0} onClick={() => { start.mutate(t("suggest.message", { name: plan.name, key: plan.key })); }}>
          {t(waiting ? "suggest.again" : "suggest.ask")}
        </Button>
        {waiting && (
          <>
            <Button size="xs" loading={taking.pending} onClick={() => { taking.send(named); }}>
              {t("suggest.acceptAll", { count: work.suggestions.length })}
            </Button>
            <Button size="xs" variant="subtle" loading={ignoring.pending} onClick={() => { ignoring.send(named); }}>
              {t("suggest.ignoreAll")}
            </Button>
          </>
        )}
      </Group>
      <Text size="xs" c="dimmed">
        {t("suggest.note")}
      </Text>
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
