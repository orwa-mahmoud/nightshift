import type { Seat, WorkerRole } from "@contracts/plans";
import { WORKER_ROLES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Group, Select, Skeleton, Stack, Text } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { MODEL_ROLES } from "@contracts/settings";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { projectTabPath } from "@shared/project-tabs";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { Section } from "@shared/ui/Section";
import { IconArrowsMaximize, IconPlayerPlay } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { assignItem, assignItemIds, choiceOfSeat, readStartOptions, seatOfChoice, setRoleDefault, startPlan, startSeatOfChoice, usePlan, useWorkers } from "./api";
import { PlanContract, PlanGates, PlanView, seatLabel } from "@shared/records/PlanView";
import { OpenFileLink, READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { BoardSection } from "./board/BoardSection";
import { CouncilsSection } from "./council/CouncilsSection";

import { Saved } from "./Saved";
import { NO_REVIEW, PlanItemCard } from "./PlanItemCard";
import { StartDialog } from "./StartDialog";

const RoleDefault = ({ role, seat, choices }: Readonly<{ role: WorkerRole; seat: Seat; choices: { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const [value, setValue] = useState<string | null>(choiceOfSeat(seat));
  return (
    <Stack gap={4}>
      <Group align="flex-end" gap="xs">
        <Select label={t(`defaults.${role}`)} placeholder={t("defaults.notSet")} data={choices} value={value} onChange={setValue} searchable style={{ flex: 1 }} />
        <Button size="xs" variant="light" disabled={value === null} onClick={() => { if (value !== null) call("workers.set", { role, seat: value }); }}>
          {tCommon("actions.save")}
        </Button>
      </Group>
      {value !== null && <ModelFlag seat={seatOfChoice(value)} />}
      <Saved shown={done} />
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

/** One plan: its gates, each item with who builds, reviews and takes over, its contract, the project's defaults, and starting it. */
export const PlanPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { projectId = "", planKey = "" } = useParams();
  const plan = usePlan(projectId, planKey);
  const trail = useProjectTrail(projectId, "plans");
  const workers = useWorkers(projectId);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const start = useClick();
  /** The start dialog is open, to confirm the branch and the settings the plan starts with. */
  const [starting, setStarting] = useState(false);
  const [fullView, setFullView] = useState(false);
  const [changingDefaults, setChangingDefaults] = useState(false);
  const items = plan.data?.plan.items ?? [];
  // Every seat the plan and the project's defaults already name: a model one of them uses stays in its picker.
  const keep = [
    ...items.flatMap((item) => [choiceOfSeat(item.worker), item.review === "none" ? null : choiceOfSeat(item.review), ...item.fallback.map((seat) => choiceOfSeat(seat))]),
    ...Object.values(WORKER_ROLES).map((role) => choiceOfSeat(workers.data?.workers[role])),
  ];
  // Each role lists the models in its own order, and the project's where it has one.
  const choices = useModelChoices({ role: MODEL_ROLES.helper, projectId, keep });
  const reviewChoices = useModelChoices({ role: MODEL_ROLES.reviewer, projectId, keep });
  const coordinatorChoices = useModelChoices({ role: MODEL_ROLES.coordinator, projectId, keep });
  const roleChoices = { coordinator: coordinatorChoices, helper: choices, reviewer: reviewChoices } as const;
  /** A plan starts only on an agent that works unattended, on any of its connections. */
  const startChoices = useModelChoices({ connections: true, needs: "worker", role: MODEL_ROLES.coordinator, projectId });
  const choiceValues = [...new Set([...choices, ...reviewChoices, ...coordinatorChoices].map((choice) => choice.value))];
  const startValues = startChoices.map((choice) => choice.value);
  const refreshPlan = () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) });

  useAction(
    () => ({
      descriptor: {
        key: "plan.assign",
        kind: ACTION_KINDS.write,
        description: "Set who builds an item of the open plan, who reviews it, and what takes over; an empty value clears it.",
        arguments: {
          type: "object",
          properties: {
            itemId: { type: "string", description: "The item's id, for an item that has one." },
            number: { type: "number", description: "The item's place in the list, from 1, for an item not yet given an id; it gets one before the change is saved." },
            worker: { type: "string", description: "`host` or `host model <id>`, or empty to use the project default." },
            review: { type: "string", description: "`host`, `host model <id>`, `none`, or empty to use the default." },
            fallback: { type: "string", description: "Seats in order, separated by `;`, or empty." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => items.length > 0,
      run: async (args) => {
        const seat = (value: unknown) => (typeof value === "string" && value !== "" ? seatOfChoice(value) : null);
        const named = typeof args.itemId === "string" && args.itemId !== "" ? items.find((item) => item.id === args.itemId) : items.find((item) => item.number === Number(args.number));
        if (named === undefined) throw new Error(`the plan has no item ${String(args.itemId ?? args.number)}`);
        // An item still without an id gets one the way Start gives it; its place in the list finds it again.
        const itemId = named.id ?? (await assignItemIds(projectId, planKey)).plan.items.find((item) => item.number === named.number)?.id ?? null;
        if (itemId === null) throw new Error(`item ${String(named.number)} of the plan was given no id`);
        const update: Record<string, unknown> = {};
        if ("worker" in args) update.worker = seat(args.worker);
        if ("review" in args) update.review = args.review === NO_REVIEW ? NO_REVIEW : seat(args.review);
        if ("fallback" in args) {
          update.fallback = textArgument(args.fallback)
            .split(";")
            .map((part) => part.trim())
            .filter((part) => part !== "")
            .map(seatOfChoice);
        }
        const result = await assignItem(projectId, planKey, itemId, update);
        refreshPlan();
        return result;
      },
    }),
    [projectId, planKey, items.map((item) => `${String(item.number)}:${item.id ?? ""}`).join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "workers.set",
        kind: ACTION_KINDS.write,
        description: "Set the project's default coordinator, helper or reviewer.",
        arguments: {
          type: "object",
          properties: {
            role: { type: "string", enum: Object.values(WORKER_ROLES), description: "Which default." },
            seat: { type: "string", enum: enumOf(choiceValues), description: "`host` or `host model <id>`." },
          },
          required: ["role", "seat"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const result = await setRoleDefault(projectId, args.role as WorkerRole, seatOfChoice(String(args.seat)));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.workers(projectId) });
        return result;
      },
    }),
    [projectId, choiceValues.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "plan.start",
        kind: ACTION_KINDS.write,
        description: "Start the open plan as a shift of its own, in the background. Without a seat it starts on the coordinator the plan names, else the project's coordinator default; without a branch, on the branch the checkout is on; without settings, on the project's own rules.",
        arguments: {
          type: "object",
          properties: {
            seat: { type: "string", enum: enumOf(startValues), description: "`host` or `host/connection`, then `model <id>` and `effort <level>` when chosen." },
            branch: { type: "string", description: "The branch the shift works on." },
            settings: { type: "string", description: "The member settings the shift reads, by name." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => plan.data !== undefined,
      run: async (args) => {
        const named = textArgument(args.seat) || (choiceOfSeat(plan.data?.plan.roles.worker) ?? "");
        const coordinator = named === "" ? (await readStartOptions(projectId)).coordinator : null;
        if (coordinator?.host === "") throw new Error("the project has no coordinator default; name the seat the shift starts on");
        const seat = coordinator ?? startSeatOfChoice(named);
        const result = await startPlan(projectId, planKey, { seat, branch: textArgument(args.branch) || null, settings: textArgument(args.settings) || null });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        return result;
      },
    }),
    [projectId, planKey, plan.data?.plan.name, choiceOfSeat(plan.data?.plan.roles.worker), startValues.join("|")],
  );

  const shown = plan.data?.plan;
  const fullEntries = shown === undefined ? [] : [{ key: shown.key, title: shown.name, filePath: shown.path, render: () => <PlanView plan={shown} /> }];

  return (
    <QueryState isPending={plan.isPending} error={plan.error} hasData={plan.data !== undefined} onRetry={() => void plan.refetch()}>
      {plan.data !== undefined && (
        <Stack gap="lg">
          <PageHeading name={plan.data.plan.name} trail={trail} />
          <PageAction label={tCommon("record.full")} icon={<IconArrowsMaximize size={16} />} onClick={() => { setFullView(true); }} />
          <StartDialog
            projectId={projectId}
            opened={starting}
            onClose={() => { setStarting(false); }}
            planSeat={choiceOfSeat(plan.data.plan.roles.worker)}
            choices={startChoices}
            error={start.error}
            onStart={(args) => { start.call("plan.start", args, () => void navigate(projectTabPath(projectId, "runs"))); }}
          />
          <Group justify="space-between" align="center">
            {plan.data.plan.path === null ? <span /> : <OpenFileLink projectId={projectId} path={plan.data.plan.path} />}
            <Button leftSection={<IconPlayerPlay size={16} />} onClick={() => { setStarting(true); }}>
              {t("start.label")}
            </Button>
          </Group>
          {/* The items are what the plan is: first, before how it is checked, who works it and where it is planned. */}
          <Section title={t("items")}>
            {items.map((item) => (
              <PlanItemCard key={`${String(item.number)}-${item.id ?? ""}`} projectId={projectId} planPath={plan.data.plan.path} item={item} roles={plan.data.plan.roles} choices={choices} reviewChoices={reviewChoices} />
            ))}
          </Section>
          <Section title={t("gates.label")}>
            <PlanGates plan={plan.data.plan} />
          </Section>
          <Section title={t("defaults.label")}>
            <QueryState
              isPending={workers.isPending}
              error={workers.error}
              hasData={workers.data !== undefined}
              onRetry={() => void workers.refetch()}
              skeleton={(
                <Group grow align="flex-start" aria-busy="true">
                  {Object.values(WORKER_ROLES).map((role) => (
                    <Skeleton key={role} height={88} radius="md" />
                  ))}
                </Group>
              )}
            >
              {workers.data !== undefined && !changingDefaults && (
                <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
                  <Group gap="lg" data-testid="project-defaults">
                    {Object.values(WORKER_ROLES).map((role) => {
                      const seat = workers.data.workers[role];
                      return (
                        <Text key={role} size="xs">
                          <Text span size="xs" c="dimmed">
                            {t(`defaults.${role}`)}:
                          </Text>{" "}
                          {seat.host === "" ? t("defaults.notSet") : seatLabel(seat)}
                        </Text>
                      );
                    })}
                  </Group>
                  <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} onClick={() => { setChangingDefaults(true); }}>
                    {t("changeRoles")}
                  </Button>
                </Group>
              )}
              {workers.data !== undefined && changingDefaults && (
                <Stack gap="xs">
                  <Group grow align="flex-start">
                    {Object.values(WORKER_ROLES).map((role) => (
                      <RoleDefault key={role} role={role} seat={workers.data.workers[role]} choices={roleChoices[role]} />
                    ))}
                  </Group>
                  <Group justify="flex-end">
                    <Button size="xs" variant="default" onClick={() => { setChangingDefaults(false); }}>
                      {tCommon("actions.close")}
                    </Button>
                  </Group>
                </Stack>
              )}
            </QueryState>
          </Section>
          <Section title={t("contract")}>
            <PlanContract plan={plan.data.plan} />
          </Section>
          <CouncilsSection projectId={projectId} planKey={planKey} />
          <BoardSection projectId={projectId} planKey={planKey} />
          <RecordReader
            projectId={projectId}
            entries={fullEntries}
            openKey={fullView ? plan.data.plan.key : null}
            onOpen={(key) => { setFullView(key !== null); }}
            surface={READER_SURFACES.full}
          />
        </Stack>
      )}
    </QueryState>
  );
};
