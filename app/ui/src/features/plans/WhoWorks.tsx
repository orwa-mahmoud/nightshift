import type { Seat } from "@contracts/agents";
import { SESSION_PURPOSES } from "@contracts/chat";
import type { Plan, PlanOrder, PlanWork } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useProjectSession } from "@shared/chat/use-project-session";
import { useFormat } from "@shared/format";
import { Dialog } from "@shared/ui/Dialog";
import { LineCard } from "@shared/ui/LineCard";
import { StateView } from "@shared/ui/StateView";
import { IconArrowsSplit2, IconHelpCircle, IconHourglass, IconListNumbers, IconRoute, IconSparkles, type Icon } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { modelNameOf } from "@shared/models/models";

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
  const format = useFormat();
  const sharedBy = (group: readonly number[]) => [...new Set(order.items.filter((item) => group.includes(item.number)).flatMap((item) => item.shares.filter((share) => group.includes(share.with)).flatMap((share) => share.files)))];
  return [
    ...(order.together.length < 2 ? [] : [{ key: "together", icon: IconArrowsSplit2, label: t("order.together.label"), items: order.together, why: t("order.together.why") }]),
    ...order.inTurn.map((group) => ({ key: `turn-${group.join("-")}`, icon: IconListNumbers, label: t("order.inTurn.label"), items: group, why: t("order.inTurn.why", { files: format.names(sharedBy(group)) }) })),
    ...order.waiting.map((number) => ({ key: `wait-${String(number)}`, icon: IconHourglass, label: t("order.waiting.label"), items: [number], why: t("order.waiting.why", { items: format.names((order.items.find((item) => item.number === number)?.waitsFor ?? [])) }) })),
    ...(order.unclear.length === 0 ? [] : [{ key: "unclear", icon: IconHelpCircle, label: t("order.unclear.label"), items: order.unclear, why: t("order.unclear.why") }]),
  ];
};

const Order = ({ order, onNameFiles }: Readonly<{ order: PlanOrder; onNameFiles: (item: number) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const lines = useOrderLines(order);
  const [firstUnclear] = order.unclear;
  if (lines.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="plan-order">
      {lines.map((line) => (
        <Group key={line.key} gap="sm" wrap="nowrap" align="flex-start" data-testid="order-line" data-order={line.key}>
          <line.icon size={18} style={{ flex: "none", marginTop: 2 }} color="var(--mantine-color-dimmed)" aria-hidden />
          <Text size="sm">
            <Text span fw={500}>
              {line.label}: {format.names(line.items)}.
            </Text>{" "}
            <Text span c="dimmed">
              <bdi>{line.why}</bdi>
            </Text>
          </Text>
        </Group>
      ))}
      {firstUnclear !== undefined && (
        <Button size="compact-xs" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={() => { onNameFiles(firstUnclear); }}>
          {t("order.unclear.name", { item: firstUnclear })}
        </Button>
      )}
    </Stack>
  );
};

/** How the items each model built went on this project, for the models with enough of them to judge by; nothing while there are none. */
const History = ({ projectId, history }: Readonly<{ projectId: string; history: PlanWork["history"] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const seatName = useSeatName(projectId);
  const titleOf = useAgentTitle();
  const known = history.filter((each) => each.enough);
  const shortName = ({ host, model }: Seat): string => [titleOf(host), modelNameOf(model ?? "")].filter((part) => part !== null).join(" · ");
  // Two variants of one model share their short name, so each keeps its own words.
  const nameOf = (seat: Seat): string => (known.filter((each) => shortName(each.seat) === shortName(seat)).length === 1 ? shortName(seat) : seatName(seat));
  if (known.length === 0) return null;
  return (
    <Stack gap={2} data-testid="plan-history">
      <Text size="sm" fw={500}>
        {t("earlier.label")}
      </Text>
      {known.map((each) => (
        <Text key={nameOf(each.seat)} size="xs" c="dimmed">
          {[`${nameOf(each.seat)}: ${t("earlier.done", { done: format.number(each.done), items: format.number(each.items) })}`, t("earlier.sentBack", { count: each.sentBack }), each.seconds === null ? undefined : t("earlier.usually", { time: format.duration(each.seconds) })].filter(isText).join(" · ")}
        </Text>
      ))}
    </Stack>
  );
};

/** What the order comes to in a few words: how many items each kind of line holds. */
const useOrderSaid = (order: PlanOrder): readonly string[] => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const kinds = [
    { label: t("order.together.label"), items: order.together.length < 2 ? 0 : order.together.length },
    { label: t("order.inTurn.label"), items: new Set(order.inTurn.flat()).size },
    { label: t("order.waiting.label"), items: order.waiting.length },
    { label: t("order.unclear.label"), items: order.unclear.length },
  ];
  return kinds.filter(({ items }) => items > 0).map(({ label, items }) => `${label}: ${format.number(items)}`);
};

/**
 * How the items are worked: what can run at the same time and why, how each model did before, and an
 * agent's suggestion of a model for each item. Nothing suggested reaches the plan until it is taken.
 */
const WhoWorks = ({ projectId, plan, work, onNameFiles, onAsked }: Readonly<{ projectId: string; plan: Plan; work: PlanWork; /** Opens an item where the files it touches are written. */ onNameFiles: (item: number) => void; /** An agent was asked for suggestions, in a conversation that is open now. */ onAsked: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("suggest.needsAgent"), { plugin: false });
  const taking = useActionClick(PLAN_ACTIONS.accept);
  const ignoring = useActionClick(PLAN_ACTIONS.ignore);
  const named = { projectId, planKey: plan.key };
  const waiting = work.suggestions.length > 0;
  const isEmpty = plan.items.length === 0;
  const problem = failure ?? taking.problem ?? ignoring.problem;
  return (
    <Stack gap="lg" data-testid="who-works">
      <Order order={work.order} onNameFiles={onNameFiles} />
      <History projectId={projectId} history={work.history} />
      <Group gap="xs">
        <Button size="xs" variant="light" leftSection={<IconSparkles size={14} />} loading={start.isPending} disabled={isEmpty} onClick={() => { start.mutate(t("suggest.message", { name: plan.name, key: plan.key }), { onSuccess: onAsked }); }}>
          {t(waiting ? "suggest.again" : "suggest.ask")}
        </Button>
        {waiting && (
          <>
            <Button size="xs" loading={taking.pending} disabled={ignoring.pending} onClick={() => { taking.send(named); }}>
              {t("suggest.acceptAll", { count: work.suggestions.length })}
            </Button>
            <Button size="xs" variant="subtle" loading={ignoring.pending} disabled={taking.pending} onClick={() => { ignoring.send(named); }}>
              {t("suggest.ignoreAll")}
            </Button>
          </>
        )}
      </Group>
      <Text size="xs" c="dimmed">
        {t(isEmpty ? "start.noItems" : "suggest.note")}
      </Text>
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};

/** How the items are worked, as a low line that says it in counts and opens the whole of it. */
export const WhoWorksLine = ({ projectId, plan, work, onNameFiles }: Readonly<{ projectId: string; plan: Plan; work: PlanWork; onNameFiles: (item: number) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [opened, setOpened] = useState(false);
  const order = useOrderSaid(work.order);
  const close = () => { setOpened(false); };
  const title = t("order.title");
  const nothing = t(plan.items.length === 0 ? "start.noItems" : "order.none");
  const said = [...order, ...(work.suggestions.length === 0 ? [] : [t("suggest.toSee", { count: work.suggestions.length })])];
  return (
    <>
      <LineCard icon={IconRoute} title={title} action={tCommon("actions.open")} about={title} onOpen={() => { setOpened(true); }} data-testid="who-works-line">
        <Text size="sm" c="dimmed">{said.length === 0 ? nothing : said.join(" · ")}</Text>
      </LineCard>
      <Dialog opened={opened} onClose={close} title={title} size="xl">
        <WhoWorks projectId={projectId} plan={plan} work={work} onAsked={close} onNameFiles={(item) => { close(); onNameFiles(item); }} />
      </Dialog>
    </>
  );
};
