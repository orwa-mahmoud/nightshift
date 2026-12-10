import type { PlanItem, Seat, WorkerRole } from "@contracts/plans";
import { WORKER_ROLES } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Button, Code, Group, Modal, MultiSelect, Paper, ScrollArea, Select, Skeleton, Stack, Text } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { projectTabPath } from "@shared/project-tabs";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { Section } from "@shared/ui/Section";
import { IconPlayerPlay } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { assignItem, choiceOfSeat, seatOfChoice, setRoleDefault, startPlan, usePlan, useWorkers } from "./api";
import { textArgument } from "@shared/catalog/catalog";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

const NO_REVIEW = "none";

const Saved = ({ shown }: Readonly<{ shown: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return shown ? (
    <Text size="xs" c="teal" role="status">
      {t("saved")}
    </Text>
  ) : null;
};

/** Runs a click through the catalog and keeps its outcome for the part of the screen that made it. */
const useClick = () => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const { t } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const call = (key: string, args: Record<string, unknown>, onDone?: () => void) => {
    setError(null);
    setDone(false);
    catalog.execute(clickCall(key, args)).then(
      (receipt) => {
        if (receipt.status === "executed") {
          setDone(true);
          onDone?.();
        } else setError(problemOf(receipt));
      },
      (cause: unknown) => { setError(cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause)); },
    );
  };
  return { call, error, done };
};

/** One item's builder, reviewer and fallback, each picked from the agents' models, saved together. */
const ItemSeats = ({ item, choices }: Readonly<{ item: PlanItem; choices: { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const [worker, setWorker] = useState<string | null>(choiceOfSeat(item.worker));
  const [review, setReview] = useState<string | null>(item.review === "none" ? NO_REVIEW : choiceOfSeat(item.review));
  const [fallback, setFallback] = useState<string[]>(item.fallback.map((seat) => choiceOfSeat(seat) ?? "").filter((value) => value !== ""));
  return (
    <Paper p="sm" radius="lg" className={surfaces.solid} data-testid="plan-item">
      <Stack gap="xs">
        <Group justify="space-between">
          <Text fw={600} size="sm">
            {item.title}
          </Text>
          <Badge variant="light">{item.state}</Badge>
        </Group>
        <Group grow align="flex-end">
          <Select label={t("worker")} placeholder={t("inherit")} data={choices} value={worker} onChange={setWorker} clearable searchable />
          <Select label={t("review")} placeholder={t("inherit")} data={[{ value: NO_REVIEW, label: t("reviewNone") }, ...choices]} value={review} onChange={setReview} clearable searchable />
          <MultiSelect label={t("fallback")} placeholder={t("inherit")} data={choices} value={fallback} onChange={setFallback} searchable />
          <Button
            size="xs"
            onClick={() => { call("plan.assign", {
                itemId: item.id,
                worker: worker ?? "",
                review: review ?? "",
                fallback: fallback.join(";"),
              }); }
            }
          >
            {tCommon("actions.save")}
          </Button>
        </Group>
        <Saved shown={done} />
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Paper>
  );
};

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
      <Saved shown={done} />
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

/** One plan: its contract, each item with who builds, reviews and takes over, the project's defaults, and starting it. */
export const PlanPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId = "", planKey = "" } = useParams();
  const plan = usePlan(projectId, planKey);
  const trail = useProjectTrail(projectId, "plans");
  const workers = useWorkers(projectId);
  const choices = useModelChoices();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const start = useClick();
  const [startOn, setStartOn] = useState<string | null>(null);
  /** The start dialog is open, to pick the agent the plan starts on. */
  const [starting, setStarting] = useState(false);
  const items = plan.data?.plan.items ?? [];
  const choiceValues = choices.map((choice) => choice.value);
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
            itemId: { type: "string", enum: items.length === 0 ? [""] : items.map((item) => item.id), description: "The item." },
            worker: { type: "string", description: "`host` or `host model <id>`, or empty to use the project default." },
            review: { type: "string", description: "`host`, `host model <id>`, `none`, or empty to use the default." },
            fallback: { type: "string", description: "Seats in order, separated by `;`, or empty." },
          },
          required: ["itemId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => items.length > 0,
      run: async (args) => {
        const seat = (value: unknown) => (typeof value === "string" && value !== "" ? seatOfChoice(value) : null);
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
        const result = await assignItem(projectId, planKey, String(args.itemId), update);
        refreshPlan();
        return result;
      },
    }),
    [projectId, planKey, items.map((item) => item.id).join("|")],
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
            seat: { type: "string", enum: choiceValues.length === 0 ? [""] : choiceValues, description: "`host` or `host model <id>`." },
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
        description: "Start the open plan as a shift of its own, in the background, on an agent.",
        arguments: {
          type: "object",
          properties: { seat: { type: "string", enum: choiceValues.length === 0 ? [""] : choiceValues, description: "`host` or `host model <id>`." } },
          required: ["seat"],
          additionalProperties: false,
        },
      },
      isAvailable: () => plan.data !== undefined,
      run: async (args) => {
        const result = await startPlan(projectId, plan.data?.plan.name ?? planKey, seatOfChoice(String(args.seat)));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        return result;
      },
    }),
    [projectId, planKey, plan.data?.plan.name, choiceValues.join("|")],
  );

  return (
    <QueryState isPending={plan.isPending} error={plan.error} hasData={plan.data !== undefined} onRetry={() => void plan.refetch()}>
      {plan.data !== undefined && (
        <Stack gap="lg">
          <PageHeading name={plan.data.plan.name} trail={trail} />
          <PageAction label={t("start.label")} icon={<IconPlayerPlay size={16} />} onClick={() => { setStarting(true); }} />
          <Modal opened={starting} onClose={() => { setStarting(false); }} title={t("start.label")} radius="lg">
            <Stack gap="sm">
              <Select placeholder={t("start.host")} data={choices} value={startOn} onChange={setStartOn} searchable comboboxProps={{ withinPortal: false }} />
              <Button fullWidth disabled={startOn === null} onClick={() => { if (startOn !== null) start.call("plan.start", { seat: startOn }, () => void navigate(projectTabPath(projectId, "runs"))); }}>
                {t("start.go")}
              </Button>
            </Stack>
          </Modal>
          {start.error !== null && <StateView state={{ kind: "failed", message: start.error }} />}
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
              {workers.data !== undefined && (
                <Group grow align="flex-start">
                  {Object.values(WORKER_ROLES).map((role) => (
                    <RoleDefault key={role} role={role} seat={workers.data.workers[role]} choices={choices} />
                  ))}
                </Group>
              )}
            </QueryState>
          </Section>
          <Section title={t("items")}>
            {items.map((item) => (
              <ItemSeats key={item.id} item={item} choices={choices} />
            ))}
          </Section>
          <Section title={t("contract")}>
            <ScrollArea.Autosize mah={360}>
              <Code block style={{ whiteSpace: "pre-wrap" }}>
                {plan.data.plan.contract}
              </Code>
            </ScrollArea.Autosize>
          </Section>
        </Stack>
      )}
    </QueryState>
  );
};
