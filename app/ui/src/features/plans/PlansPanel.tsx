import { ITEM_STATES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Accordion, ActionIcon, Alert, Button, Group, Progress, ScrollArea, Skeleton, Stack, Text, Tooltip } from "@mantine/core";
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
import { IconClipboardList, IconLayoutSidebarRightExpand, IconPlus } from "@tabler/icons-react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { usePlans } from "@shared/plans/use-plans";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useContractTemplates } from "./api";
import { PLANS_PAGE_PATHS } from "./paths";
import { enumOf, projectIdField } from "@shared/catalog/arguments";
import { SESSION_PURPOSES } from "@contracts/chat";
import { useProjectSession } from "@shared/chat/use-project-session";

const PERCENT = 100;

/** One plan's card: its name, and how many of its items are still open. */
const PlanCard = ({ plan, onRead }: Readonly<{ plan: Plan; onRead: (plan: Plan) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const open = plan.items.filter((item) => item.state === ITEM_STATES.open).length;
  const total = plan.items.length;
  return (
    <Stack gap="xs" data-testid="plan-card">
      <Group gap={8} wrap="nowrap">
        <IconClipboardList size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
        <CardTitle fw={600} lineClamp={2}>
          {plan.name}
        </CardTitle>
      </Group>
      <Progress value={total === 0 ? 0 : ((total - open) / total) * PERCENT} color="teal" size="sm" radius="xl" />
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {t("openOfTotal", { open, total })}
        </Text>
        <Tooltip label={t("read")}>
          <ActionIcon variant="subtle" size="sm" aria-label={`${t("read")}: ${plan.name}`} onClick={(event) => { event.stopPropagation(); onRead(plan); }}>
            <IconLayoutSidebarRightExpand size={14} />
          </ActionIcon>
        </Tooltip>
      </Group>
    </Stack>
  );
};

/** A project's waiting plans, each with how many items it holds and how many are open. */
export const PlansPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const plans = usePlans(projectId);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("new.needsAgent"));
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
      { key: "items", header: t("columns.items"), accessor: (plan) => plan.items.length },
      { key: "open", header: t("columns.open"), accessor: (plan) => plan.items.filter((item) => item.state === ITEM_STATES.open).length },
    ],
    [t],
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
      <Group justify="flex-end" gap="sm">
        <Button size="sm" leftSection={<IconPlus size={16} />} loading={start.isPending} onClick={() => { start.mutate(t("new.message")); }}>
          {t("new.label")}
        </Button>
      </Group>
      {failure !== null && (
        <Alert color="red" variant="light" role="alert">
          {failure}
        </Alert>
      )}
      <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
        {plans.data?.plans.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("empty") }} />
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
      <ContractTemplates projectId={projectId} />
    </Stack>
  );
};

/** The contract a new plan starts from, as the installed plugin ships it. */
const ContractTemplates = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const templates = useContractTemplates(projectId);
  const list = templates.data?.templates ?? [];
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
            <Accordion.Item key={template.id} value={template.id}>
              <Accordion.Control>{t(`templates.${template.id}`)}</Accordion.Control>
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
