import type { Plan } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Accordion, Code, ScrollArea, Skeleton, Stack } from "@mantine/core";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { usePlans } from "@shared/plans/use-plans";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { CatalogTable } from "@shared/table/CatalogTable";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useContractTemplates } from "./api";
import { PLANS_PAGE_PATHS } from "./paths";

/** A project's waiting plans, each with how many items it holds and how many are open. */
export const PlansPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const plans = usePlans(projectId);
  const navigate = useNavigate();
  const keys = (plans.data?.plans ?? []).map((plan) => plan.key);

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
      <QueryState isPending={plans.isPending} error={plans.error} onRetry={() => void plans.refetch()}>
        {plans.data?.plans.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("empty") }} />
        ) : (
          <CatalogTable<Plan>
            tableId={`plans-${projectId}`}
            label={t("table")}
            rows={plans.data?.plans ?? []}
            rowKey={(plan) => plan.key}
            onRowClick={(plan) => void navigate(fillPath(PLANS_PAGE_PATHS.plan, { projectId, planKey: plan.key }))}
            columns={[
              { key: "name", header: t("columns.name"), sortable: true },
              { key: "items", header: t("columns.items"), accessor: (plan) => plan.items.length },
              { key: "open", header: t("columns.open"), accessor: (plan) => plan.items.filter((item) => item.state === ITEM_STATES.open).length },
            ]}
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
  if (templates.error !== null) return <StateView state={{ kind: "failed", message: t("templates.failed") }} />;
  if (templates.isPending) return <Skeleton height={48} radius="md" aria-busy="true" />;
  if (list.length === 0) return null;
  return (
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
  );
};
