import { useListColumns } from "@shared/table/list-columns";
import { ITEM_STATES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Progress, Stack, Text, Tooltip } from "@mantine/core";
import { PlanView } from "@shared/records/PlanView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import type { Plan } from "@contracts/plans";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { useFormat } from "@shared/format";
import type { ColumnInput } from "@adapttable/mantine";
import { useCallback, useMemo, useState } from "react";
import { IconArrowsMaximize, IconClipboardList, IconTrash } from "@tabler/icons-react";
import { useAction } from "@shared/catalog/context";
import { usePlans } from "@shared/plans/use-plans";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useContractTemplates } from "./api";
import type { FindRequest } from "./FindFields";
import { DeleteDialog } from "./ManagePlan";
import { NewPlanDialog, type PlanPicks } from "./NewPlanDialog";
import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { planPagePath } from "./paths";
import { enumOf, projectIdField } from "@shared/catalog/arguments";
import { SESSION_PURPOSES } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";
import { PagePrimary } from "@shared/ui/PageActions";
import { type FirstMessage, useProjectSession } from "@shared/chat/use-project-session";

const PERCENT = 100;

const createdOf = (plan: Plan): string => plan.created ?? "";

/** The plans with the one made last on top; one whose date cannot be read comes after the rest. */
const newestFirst = (plans: readonly Plan[]): Plan[] => plans.toSorted((left, right) => createdOf(right).localeCompare(createdOf(left)));

const openItemsOf = (plan: Plan): number => plan.items.filter((item) => item.state === ITEM_STATES.open).length;

/** How many items a plan holds; and once some are done, how many are left, in words and as a bar. */
const OpenItems = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const total = plan.items.length;
  const open = openItemsOf(plan);
  if (open === total) return <Text size="xs">{t("itemCount", { count: total })}</Text>;
  return (
    <Stack gap={4} miw={120}>
      <Text size="xs">{t("openOfTotal", { open, total })}</Text>
      <Progress value={((total - open) / total) * PERCENT} color="teal" size="sm" radius="xl" />
    </Stack>
  );
};

/** What can be done with a plan from the list. */
interface PlanTold {
  readonly onRead: (plan: Plan) => void;
  readonly onDelete: (plan: Plan) => void;
}

/** Reads a plan whole, over the list, or deletes it once the person confirms. */
const PlanButtons = ({ plan, onRead, onDelete }: PlanTold & Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const buttons = [
    { label: t("read"), Icon: IconArrowsMaximize, look: {}, press: onRead },
    { label: t("manage.delete.label"), Icon: IconTrash, look: { color: "red" }, press: onDelete },
  ];
  return (
    <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
      {buttons.map(({ label, Icon, look, press }) => (
        <Tooltip key={label} label={label}>
          <ActionIcon variant="subtle" size="sm" {...look} aria-label={`${label}: ${plan.name}`} onClick={(event) => { event.stopPropagation(); press(plan); }}>
            <Icon size={14} />
          </ActionIcon>
        </Tooltip>
      ))}
    </Group>
  );
};

const buttonsCell = (told: PlanTold) => (plan: Plan) => <PlanButtons plan={plan} {...told} />;

const itemsCell = (plan: Plan) => <OpenItems plan={plan} />;

const agentsCell = (plan: Plan) => <AssignedAgents assigned={plan.assigned} />;

/** The day and time a plan was made. */
const Created = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  if (plan.created === null) return null;
  return <Text size="xs" c="dimmed">{t("created", { when: format.dateTime(plan.created) })}</Text>;
};

/** One plan's card: its name, how many of its items are still open, when it was made, and the agents its items are assigned to. */
const PlanCard = ({ plan, ...told }: PlanTold & Readonly<{ plan: Plan }>) => (
  <Stack gap="xs" data-testid="plan-card">
    <Group gap={8} wrap="nowrap">
      <IconClipboardList size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
      <CardTitle fw={600}>
        {plan.name}
      </CardTitle>
    </Group>
    <Group justify="space-between" wrap="nowrap">
      <OpenItems plan={plan} />
      <PlanButtons plan={plan} {...told} />
    </Group>
    <Created plan={plan} />
    {/* The Coordinator alone is every plan's crew. */}
    {assignedInAll(plan.assigned) > 1 && <AssignedAgents assigned={plan.assigned} />}
  </Stack>
);

/** A project's waiting plans, the newest first, each with how many items it holds and how many are open. */
export const PlansPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const plans = usePlans(projectId);
  const rows = useMemo(() => newestFirst(plans.data?.plans ?? []), [plans.data]);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("new.needsAgent"));
  const templates = useContractTemplates(projectId);
  const [choosing, setChoosing] = useState(false);
  const contracts = templates.data?.contracts ?? [];
  const itemTemplates = templates.data?.items ?? [];
  const profiles = templates.data?.profiles ?? [];
  const newPlan = useCallback(() => { setChoosing(true); }, []);
  const say = useCallback((first: string | FirstMessage) => { start.mutate(first, { onSuccess: () => { setChoosing(false); } }); }, [start]);
  /** Has the agent give the skills to the shift; the conversation has them for itself alone. */
  const shiftSkills = useCallback((asked: "new.pickedSkills" | "new.find.message.skills", skills: readonly SkillRef[]) => {
    const names = skills.map(({ source, key }) => `${source}/${key}`);
    return names.length === 0 ? [] : [t(asked, { words: names.map((name) => `with ${JSON.stringify(name)}`).join(" ") })];
  }, [t]);
  const find = useCallback(({ sought, ready, hours, profile, skills }: FindRequest) => {
    const said = [
      t(`new.find.message.${sought}`, { keys: ready.map((key) => `\`${key}\``).join(", ") }),
      ...(hours === null ? [] : [t("new.find.message.hours", { hours })]),
      ...(profile === null ? [] : [t("new.find.message.profile", { profile })]),
      ...shiftSkills("new.find.message.skills", skills),
      t("new.find.message.show"),
    ];
    say({ message: said.join(" "), skills });
  }, [say, shiftSkills, t]);
  const startWith = useCallback((picks: PlanPicks | null, skills: readonly SkillRef[]) => {
    const said = [
      t("new.message"),
      ...(picks === null ? [] : [t("new.picks", { contract: picks.contract, itemTemplate: picks.itemTemplate })]),
      ...(picks?.profile == null ? [] : [t("new.pickedProfile", { profile: picks.profile })]),
      ...shiftSkills("new.pickedSkills", skills),
    ];
    say({ message: said.join(" "), skills });
  }, [say, shiftSkills, t]);
  const navigate = useNavigate();
  const keys = (plans.data?.plans ?? []).map((plan) => plan.key);
  const openPlan = useCallback((planKey: string) => void navigate(planPagePath(projectId, planKey)), [navigate, projectId]);
  /** The window closes with the plan it made: its name is that plan's from then on. */
  const openMade = useCallback((planKey: string) => { setChoosing(false); openPlan(planKey); }, [openPlan]);
  const [reading, setReading] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<Plan | null>(null);
  const told = useMemo<PlanTold>(() => ({ onRead: (plan) => { setReading(plan.key); }, onDelete: setDeleting }), []);
  const planCard = useCallback((plan: Plan) => <PlanCard plan={plan} {...told} />, [told]);
  const planEntries = useMemo<readonly RecordEntry[]>(
    () => rows.map((plan) => ({ key: plan.key, title: plan.name, filePath: plan.path, render: () => <PlanView plan={plan} /> })),
    [rows],
  );
  const shared = useListColumns();
  const planColumns = useMemo<ColumnInput<Plan>[]>(
    () => [
      { key: "name", header: shared.name, sortable: true },
      { key: "items", header: t("columns.items"), sortable: true, sortValue: (plan) => plan.items.length, accessor: itemsCell },
      { key: "agents", header: t("columns.agents"), sortable: true, sortValue: (plan) => assignedInAll(plan.assigned), accessor: agentsCell },
      shared.created({ at: (plan) => plan.created }),
      shared.updated({ at: (plan) => plan.updated }),
      { key: "actions", header: tCommon("columns.actions"), accessor: buttonsCell(told) },
    ],
    [t, tCommon, told, shared],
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
      run: async (args) => navigate(planPagePath(String(args.projectId), String(args.planKey))),
    }),
    [keys.join("|"), navigate],
  );

  return (
    <Stack gap="md">
      <PagePrimary label={t("new.label")} loading={start.isPending || templates.isPending} onClick={newPlan} />
      {choosing && <NewPlanDialog projectId={projectId} onClose={() => { setChoosing(false); }} contracts={contracts} items={itemTemplates} profiles={profiles} onReadAgain={templates.isError ? () => void templates.refetch() : undefined} onStart={startWith} onFind={find} onCreated={openMade} busy={start.isPending} failure={failure} />}
      <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
        {plans.data?.plans.length === 0 ? (
          <StateView state={{ kind: "empty", icon: IconClipboardList, title: t("emptyTitle"), message: t("empty"), action: { label: t("new.label"), onClick: newPlan } }} />
        ) : (
          <CatalogTable<Plan>
            tableId={`plans-${projectId}`}
            label={t("table")}
            rows={rows}
            rowKey={(plan) => plan.key}
            onRowClick={(plan) => { openPlan(plan.key); }}
            columns={planColumns}
            card={planCard}
          />
        )}
      </QueryState>
      {deleting !== null && <DeleteDialog projectId={projectId} plan={deleting} onClose={() => { setDeleting(null); }} />}
      <RecordReader projectId={projectId} entries={planEntries} openKey={reading} onOpen={setReading} />
    </Stack>
  );
};
