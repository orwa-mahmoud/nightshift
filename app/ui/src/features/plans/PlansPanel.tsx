import { ITEM_STATES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Accordion, Code, Group, Progress, ScrollArea, Skeleton, Stack, Text } from "@mantine/core";
import type { Plan } from "@contracts/plans";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { ColumnInput } from "@adapttable/mantine";
import { useCallback, useMemo } from "react";
import { IconClipboardList } from "@tabler/icons-react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { usePlans } from "@shared/plans/use-plans";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useContractTemplates } from "./api";
import { PLANS_PAGE_PATHS } from "./paths";

const PERCENT = 100;

/** One plan's card: its name, and how many of its items are still open. */
const PlanCard = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const open = plan.items.filter((item) => item.state === ITEM_STATES.open).length;
  const total = plan.items.length;
  return (
    <Stack gap="xs" style={{ cursor: "pointer" }} data-testid="plan-card">
      <Group gap={8} wrap="nowrap">
        <IconClipboardList size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
        <Text fw={600} lineClamp={2}>
          {plan.name}
        </Text>
      </Group>
      <Progress value={total === 0 ? 0 : ((total - open) / total) * PERCENT} color="teal" size="sm" radius="xl" />
      <Text size="xs" c="dimmed">
        {t("openOfTotal", { open, total })}
      </Text>
    </Stack>
  );
};

/** A project's waiting plans, each with how many items it holds and how many are open. */
export const PlansPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const plans = usePlans(projectId);
  const navigate = useNavigate();
  const keys = (plans.data?.plans ?? []).map((plan) => plan.key);
  const openPlan = useCallback((plan: Plan) => void navigate(fillPath(PLANS_PAGE_PATHS.plan, { projectId, planKey: plan.key })), [navigate, projectId]);
  const planCard = useCallback((plan: Plan) => <PlanCard plan={plan} />, []);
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
            projectId: { type: "string", description: "The project's id." },
            planKey: { type: "string", enum: keys.length === 0 ? [""] : keys, description: "The plan to open." },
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
                  <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
                    {template.text}
                  </Code>
                </ScrollArea.Autosize>
              </Accordion.Panel>
            </Accordion.Item>
          ))}
        </Accordion>
      )}
    </QueryState>
  );
};
