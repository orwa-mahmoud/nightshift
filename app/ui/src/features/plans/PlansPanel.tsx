import { ITEM_STATES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Accordion, ActionIcon, Alert, Group, Progress, ScrollArea, Skeleton, Stack, Text, Tooltip } from "@mantine/core";
import { PlanView } from "@shared/records/PlanView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import type { Plan } from "@contracts/plans";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import type { ColumnInput } from "@adapttable/mantine";
import { useCallback, useMemo, useState } from "react";
import { IconClipboardList, IconArrowsMaximize } from "@tabler/icons-react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { usePlans } from "@shared/plans/use-plans";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useContractTemplates } from "./api";
import { asksForPicks, NewPlanDialog, type PlanPicks } from "./NewPlanDialog";
import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { PLANS_PAGE_PATHS } from "./paths";
import { enumOf, projectIdField } from "@shared/catalog/arguments";
import { SESSION_PURPOSES } from "@contracts/chat";
import { PagePrimary } from "@shared/ui/PageActions";
import { useProjectSession } from "@shared/chat/use-project-session";

const PERCENT = 100;

const openItemsOf = (plan: Plan): number => plan.items.filter((item) => item.state === ITEM_STATES.open).length;

/** How far a plan is, and how many of its items are left. */
const PlanProgress = ({ plan }: Readonly<{ plan: Plan }>) => {
  const total = plan.items.length;
  return <Progress value={total === 0 ? 0 : ((total - openItemsOf(plan)) / total) * PERCENT} color="teal" size="sm" radius="xl" />;
};

/** Reads a plan whole, over the list. */
const ReadPlan = ({ plan, onRead }: Readonly<{ plan: Plan; onRead: (plan: Plan) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Tooltip label={t("read")}>
      <ActionIcon variant="subtle" size="sm" aria-label={`${t("read")}: ${plan.name}`} onClick={(event) => { event.stopPropagation(); onRead(plan); }}>
        <IconArrowsMaximize size={14} />
      </ActionIcon>
    </Tooltip>
  );
};

const readCell = (onRead: (plan: Plan) => void) => (plan: Plan) => <ReadPlan plan={plan} onRead={onRead} />;

/** How many of a plan's items are open, in words and as a bar. */
const OpenItems = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap={4} miw={120}>
      <Text size="xs">{t("openOfTotal", { open: openItemsOf(plan), total: plan.items.length })}</Text>
      <PlanProgress plan={plan} />
    </Stack>
  );
};
const openCell = (plan: Plan) => <OpenItems plan={plan} />;

const agentsCell = (plan: Plan) => <AssignedAgents assigned={plan.assigned} />;

/** One plan's card: its name, how many of its items are still open, and the agents they are assigned to. */
const PlanCard = ({ plan, onRead }: Readonly<{ plan: Plan; onRead: (plan: Plan) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap="xs" data-testid="plan-card">
      <Group gap={8} wrap="nowrap">
        <IconClipboardList size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
        <CardTitle fw={600} lineClamp={2}>
          {plan.name}
        </CardTitle>
      </Group>
      <PlanProgress plan={plan} />
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {t("openOfTotal", { open: openItemsOf(plan), total: plan.items.length })}
        </Text>
        <ReadPlan plan={plan} onRead={onRead} />
      </Group>
      <AssignedAgents assigned={plan.assigned} />
    </Stack>
  );
};

/** A project's waiting plans, each with how many items it holds and how many are open. */
export const PlansPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const plans = usePlans(projectId);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("new.needsAgent"));
  const templates = useContractTemplates(projectId);
  const [choosing, setChoosing] = useState(false);
  const contracts = templates.data?.contracts ?? [];
  const itemTemplates = templates.data?.items ?? [];
  const profiles = templates.data?.profiles ?? [];
  // Entering planning asks which plan contract and plan item template only when a catalog offers more than one.
  const newPlan = useCallback(() => {
    if (asksForPicks(contracts, itemTemplates, profiles)) setChoosing(true);
    else start.mutate(t("new.message"));
  }, [contracts, itemTemplates, profiles, start, t]);
  const startWith = useCallback((picks: PlanPicks) => {
    setChoosing(false);
    const profile = picks.profile === null ? "" : ` ${t("new.pickedProfile", { profile: picks.profile })}`;
    start.mutate(`${t("new.message")} ${t("new.picks", { contract: picks.contract, itemTemplate: picks.itemTemplate })}${profile}`);
  }, [start, t]);
  const navigate = useNavigate();
  const keys = (plans.data?.plans ?? []).map((plan) => plan.key);
  const openPlan = useCallback((plan: Plan) => void navigate(fillPath(PLANS_PAGE_PATHS.plan, { projectId, planKey: plan.key })), [navigate, projectId]);
  const [reading, setReading] = useState<string | null>(null);
  const readPlan = useCallback((plan: Plan) => { setReading(plan.key); }, []);
  const planCard = useCallback((plan: Plan) => <PlanCard plan={plan} onRead={readPlan} />, [readPlan]);
  const planEntries = useMemo<readonly RecordEntry[]>(
    () => (plans.data?.plans ?? []).map((plan) => ({ key: plan.key, title: plan.name, filePath: plan.path, render: () => <PlanView plan={plan} /> })),
    [plans.data],
  );
  const planColumns = useMemo<ColumnInput<Plan>[]>(
    () => [
      { key: "name", header: t("columns.name"), sortable: true },
      { key: "items", header: t("columns.items"), sortable: true, sortValue: (plan) => plan.items.length, accessor: (plan) => plan.items.length },
      {
        key: "open",
        header: t("columns.open"),
        sortable: true,
        sortValue: openItemsOf,
        accessor: openCell,
      },
      { key: "agents", header: t("columns.agents"), sortable: true, sortValue: (plan) => assignedInAll(plan.assigned), accessor: agentsCell },
      { key: "actions", header: tCommon("columns.actions"), accessor: readCell(readPlan) },
    ],
    [t, tCommon, readPlan],
  );

  useAction(
    () => ({
      descriptor: {
        key: "plan.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the project's plans: its contract, items, and who builds and reviews each.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            planKey: { type: "string", enum: enumOf(keys), description: "The plan to open." },
          },
          required: ["projectId", "planKey"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keys.length > 0,
      run: async (args) => navigate(fillPath(PLANS_PAGE_PATHS.plan, { projectId: String(args.projectId), planKey: String(args.planKey) })),
    }),
    [keys.join("|"), navigate],
  );

  return (
    <Stack gap="md">
      <PagePrimary label={t("new.label")} loading={start.isPending || templates.isPending} onClick={newPlan} />
      {choosing && <NewPlanDialog opened onClose={() => { setChoosing(false); }} contracts={contracts} items={itemTemplates} profiles={profiles} onStart={startWith} busy={start.isPending} />}
      {failure !== null && (
        <Alert color="red" variant="light" role="alert">
          {failure}
        </Alert>
      )}
      <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
        {plans.data?.plans.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("empty"), action: { label: t("new.label"), onClick: newPlan } }} />
        ) : (
          <CatalogTable<Plan>
            tableId={`plans-${projectId}`}
            label={t("table")}
            rows={plans.data?.plans ?? []}
            rowKey={(plan) => plan.key}
            onRowClick={openPlan}
            columns={planColumns}
            card={planCard}
          />
        )}
      </QueryState>
      <RecordReader projectId={projectId} entries={planEntries} openKey={reading} onOpen={setReading} />
      <ContractTemplates templates={templates} />
    </Stack>
  );
};

/** The plan contracts a new plan can start from, as a plan takes each, the one in use first. */
const ContractTemplates = ({ templates }: Readonly<{ templates: ReturnType<typeof useContractTemplates> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const list = [...(templates.data?.contracts ?? [])].sort((a, b) => Number(b.inUse) - Number(a.inUse));
  return (
    <QueryState
      isPending={templates.isPending}
      error={templates.error}
      hasData={templates.data !== undefined}
      onRetry={() => void templates.refetch()}
      skeleton={<Skeleton height={48} radius="md" aria-busy="true" />}
      failureMessage={t("templates.failed")}
    >
      {list.length > 0 && (
        <Accordion variant="separated">
          {list.map((template) => (
            <Accordion.Item key={template.key} value={template.key}>
              <Accordion.Control>{t(template.inUse ? "templates.inUse" : "templates.contract", { title: template.title })}</Accordion.Control>
              <Accordion.Panel>
                <ScrollArea.Autosize mah={360}>
                  <Blocks blocks={parseBlocks(template.text)} />
                </ScrollArea.Autosize>
              </Accordion.Panel>
            </Accordion.Item>
          ))}
        </Accordion>
      )}
    </QueryState>
  );
};
