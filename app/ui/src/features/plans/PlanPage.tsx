import { seatText } from "@contracts/agents";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import type { Assignment, MisreadLine, Plan, PlanAgent, PlanRoles, Seat, SeatRole } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES, SEAT_ROLES } from "@contracts/plans";
import { HTTP_STATUS } from "@contracts/api";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Group, Select, Skeleton, Stack, Text } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { MODEL_ROLES } from "@contracts/settings";
import { ApiError } from "@shared/api/client";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { projectTabPath } from "@shared/project-tabs";
import { schedulePlanPath } from "@shared/schedules/paths";
import { InPageBar, PageAction, PageHeading, PrimaryButton } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { Section } from "@shared/ui/Section";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { useViewParam } from "@shared/hooks/use-view-param";
import { IconAdjustments, IconArrowsMaximize, IconCalendarTime, IconFileText, IconListCheck, IconMessages, IconPlayerPlay, IconPlus, IconUsers } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";
import { choiceOfSeat, readStartOptions, seatOfChoice, setRoleDefault, startPlan, startSeatOfChoice, usePlan, usePlanAgents, usePlanWork, useWorkers } from "./api";
import { PlanGates, PlanView } from "@shared/records/PlanView";
import { OpenFileLink, READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { BoardSection } from "./board/BoardSection";
import { CouncilsSection } from "./council/CouncilsSection";

import { AssignedAgents } from "./assignments/AssignedAgents";
import { PlanInHandProvider } from "./assignments/context";
import { reviewerSaid } from "./assignments/lines";
import { PlanProblems, type ProblemPlace, usePlanProblems } from "./assignments/PlanProblems";
import { seatSaid } from "./assignments/said";
import { seatOfAgent } from "./assignments/use-words";
import { Saved } from "./Saved";
import { ContractEditor, sectionOf } from "./ContractEditor";
import { ItemEditor } from "./ItemEditor";
import { ManagePlan } from "./ManagePlan";
import { PlanItemCard } from "./PlanItemCard";
import { PlanLacks, type PlanPart } from "./PlanLacks";
import { GATES_HEADING, TextEditor } from "./TextEditor";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { ShiftSettings } from "./ShiftSettings";
import { StartDialog } from "./StartDialog";
import { StartedUnwatched, type UnwatchedStart } from "./StartedUnwatched";
import { WhoWorks } from "./WhoWorks";

/**
 * The agent a plan's shift starts on, as a picker value: its Coordinator as it would work, so a
 * model its character prefers is the one shown, else the one its contract names for every item.
 */
const mainOf = (plan: Plan | undefined, agents: readonly PlanAgent[] | undefined): string | null => {
  const coordinator = agents?.find((agent) => agent.place === PLAN_PLACES.coordinator);
  const named = coordinator === undefined || coordinator.host?.from === ASSIGNMENT_ORIGINS.project ? null : seatOfAgent(coordinator);
  const seat = named ?? seatSaid(plan?.team.coordinator) ?? seatSaid(plan?.roles.builder);
  return seat === null ? null : seatText(seat);
};

const RoleDefault = ({ role, seat, choices }: Readonly<{ role: SeatRole; seat: Seat; choices: { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const [value, setValue] = useState<string | null>(choiceOfSeat(seat));
  return (
    <Stack gap={4}>
      <Group align="flex-end" gap="xs">
        <Select label={t(`defaults.${role}`)} placeholder={t("defaults.notSet")} data={choices} value={value} onChange={setValue} searchable style={{ flex: 1 }} />
        <Button size="xs" variant="light" disabled={value === null} onClick={() => { if (value !== null) call("agents.set", { role, seat: value }); }}>
          {tCommon("actions.save")}
        </Button>
      </Group>
      {value !== null && <ModelFlag seat={seatOfChoice(value)} />}
      <Saved shown={done} />
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

/** What stands in the way of who the plan names, above everything else it says; nothing when nothing does. */
const ProblemsSection = ({ misread, onPick }: Readonly<{ misread: readonly MisreadLine[]; onPick: (place: ProblemPlace) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  if (usePlanProblems(misread).none) return null;
  return (
    <Section title={t("agents.problems.label")}>
      <PlanProblems misread={misread} onPick={onPick} />
    </Section>
  );
};

/** Every line of a plan that names an agent. */
const namedIn = (plan: Plan): readonly (Assignment | null)[] => {
  const ofRoles = ({ builder, review, fallback }: PlanRoles) => [builder, reviewerSaid(review), ...fallback];
  return [
    plan.team.coordinator,
    ...(plan.team.builders?.seats ?? []).map(({ seat }) => seat),
    ...ofRoles(plan.roles),
    ...plan.items.flatMap((item) => [...ofRoles(item), ...(item.competition?.candidates ?? []), ...(item.competition?.judge.agents ?? [])]),
  ];
};

/** The parts of a plan's page, in the order a person needs them: the work, who does it, how the shift runs, its contract, and planning it together. */
const VIEWS = { items: "items", team: "team", settings: "settings", contract: "contract", council: "council" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];
const VIEW_ICON = 14;
const VIEW_ICONS: Readonly<Record<View, ReactNode>> = {
  [VIEWS.items]: <IconListCheck size={VIEW_ICON} />,
  [VIEWS.team]: <IconUsers size={VIEW_ICON} />,
  [VIEWS.settings]: <IconAdjustments size={VIEW_ICON} />,
  [VIEWS.contract]: <IconFileText size={VIEW_ICON} />,
  [VIEWS.council]: <IconMessages size={VIEW_ICON} />,
};

/** One part of the page. A part not shown stays, so its actions and what was typed in it do. */
const Part = ({ shown, children }: Readonly<{ shown: boolean; children: ReactNode }>) => (
  <div hidden={!shown}>
    <Stack gap="lg">{children}</Stack>
  </div>
);

/** One plan: its gates, each item with who builds, reviews and takes over, its contract, the project's defaults, and starting it. */
export const PlanPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  // The words an agent's fields need, read with the page: asked for later, they would blank it while they load.
  useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const { projectId = "", planKey = "" } = useParams();
  const nameOf = useSeatName(projectId);
  const plan = usePlan(projectId, planKey);
  const trail = useProjectTrail(projectId, "plans");
  const workers = useWorkers(projectId);
  const work = usePlanWork(projectId, planKey);
  const assigned = usePlanAgents(projectId, planKey);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const start = useClick();
  const [unwatched, setUnwatched] = useState<UnwatchedStart | null>(null);
  /** Whether the last start's shift has no watchman, which the window then says before it closes. */
  const startedUnwatched = useRef(false);
  /** The start dialog is open, to confirm the branch and the settings the plan starts with. */
  const [starting, setStarting] = useState(false);
  const [fullView, setFullView] = useState(false);
  const [changingDefaults, setChangingDefaults] = useState(false);
  const items = plan.data?.plan.items ?? [];
  // Every seat the plan and the project's defaults already name: a model one of them uses stays in its picker.
  const shown = plan.data?.plan;
  const keep = [
    ...(shown === undefined ? [] : namedIn(shown).map((said) => choiceOfSeat(said))),
    ...(assigned.data?.agents ?? []).map((agent) => choiceOfSeat(seatOfAgent(agent))),
    ...Object.values(SEAT_ROLES).map((role) => choiceOfSeat(workers.data?.agents[role])),
  ];
  // Each role lists the models in its own order, and the project's where it has one.
  const choices = useModelChoices({ role: MODEL_ROLES.builder, projectId, keep });
  const reviewChoices = useModelChoices({ role: MODEL_ROLES.reviewer, projectId, keep });
  const coordinatorChoices = useModelChoices({ role: MODEL_ROLES.coordinator, projectId, keep });
  const roleChoices = { coordinator: coordinatorChoices, builder: choices, reviewer: reviewChoices } as const;
  /** A plan starts only on an agent that works unattended, on any of its connections. */
  const startChoices = useModelChoices({ connections: true, needs: "shift", role: MODEL_ROLES.coordinator, projectId });
  const choiceValues = [...new Set([...choices, ...reviewChoices, ...coordinatorChoices].map((choice) => choice.value))];
  const startValues = startChoices.map((choice) => choice.value);
  /** What a click on the list of what is missing opens: an item's part, or the gates. */
  const [picked, setPicked] = useState<{ readonly place: PlanPart; readonly ask: number } | null>(null);
  const [adding, setAdding] = useState(false);
  const [editingGates, setEditingGates] = useState(false);
  const [view, show] = useViewParam<View>("part", Object.values(VIEWS));
  const pick = (place: PlanPart) => {
    show("gates" in place ? VIEWS.settings : VIEWS.items);
    if ("gates" in place) setEditingGates(true);
    else setPicked((before) => ({ place, ask: (before?.ask ?? 0) + 1 }));
  };
  /** Shows where a problem is settled: on its item, or with who works the whole plan. */
  const pickLine = (line: ProblemPlace) => {
    setStarting(false);
    if ("repositories" in line) pick({ item: line.repositories, part: "repositories" });
    else if ("item" in line && line.item !== null) pick({ item: line.item, part: "roles" });
    else show(VIEWS.team);
  };
  const pickedOf = (item: number) => (picked !== null && "item" in picked.place && picked.place.item === item ? { part: picked.place.part, ask: picked.ask } : null);

  useAction(
    () => ({
      descriptor: {
        key: "agents.set",
        kind: ACTION_KINDS.write,
        description: "Set the project's default Coordinator, Builder or Reviewer.",
        arguments: {
          type: "object",
          properties: {
            role: { type: "string", enum: Object.values(SEAT_ROLES), description: "Which default." },
            seat: { type: "string", enum: enumOf(choiceValues), description: "`host` or `host model <id>`." },
          },
          required: ["role", "seat"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const result = await setRoleDefault(projectId, args.role as SeatRole, seatOfChoice(String(args.seat)));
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
        description: "Start the open plan as a shift of its own, in the background. Without a seat it starts on the coordinator the plan names, else the project's Coordinator default; without a branch, on a new one the Coordinator names; without settings, on the project's own rules.",
        arguments: {
          type: "object",
          properties: {
            seat: { type: "string", enum: enumOf(startValues), description: "`host` or `host/connection`, then `model <id>` and `effort <level>` when chosen." },
            branch: { type: "string", description: "The branch to work on, used as written; left out, the Coordinator names it from the plan." },
            branchInstruction: { type: "string", description: "How the Coordinator should name the branch, in the person's words; only without branch." },
            settings: { type: "string", description: "The member settings the shift reads, by name." },
            trustFolder: { type: "boolean", description: "Only when the person said they trust the project's folder, after a start answered folder-untrusted: the agent may then run code there." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => plan.data !== undefined,
      run: async (args) => {
        const named = textArgument(args.seat) || (mainOf(plan.data?.plan, assigned.data?.agents) ?? "");
        const coordinator = named === "" ? (await readStartOptions(projectId, planKey)).coordinator : null;
        if (coordinator?.host === "") throw new Error("the project has no coordinator default; name the seat the shift starts on");
        const seat = coordinator ?? startSeatOfChoice(named);
        const result = await startPlan(projectId, planKey, { seat, branch: textArgument(args.branch) || null, branchInstruction: textArgument(args.branchInstruction), settings: textArgument(args.settings) || null, trustFolder: args.trustFolder === true });
        startedUnwatched.current = result.unwatched !== undefined;
        if (result.unwatched !== undefined) setUnwatched({ shiftId: result.shiftId, reason: result.unwatched.reason });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return result;
      },
    }),
    [projectId, planKey, plan.data?.plan.name, mainOf(plan.data?.plan, assigned.data?.agents), startValues.join("|")],
  );

  const fullEntries = shown === undefined ? [] : [{ key: shown.key, title: shown.name, filePath: shown.path, render: () => <PlanView plan={shown} /> }];

  // A start moves the plan into its shift before the agent is up, so the plan can be gone while the window still waits, or has why the agent did not start.
  const movedOn = plan.error instanceof ApiError && plan.error.status === HTTP_STATUS.notFound && (start.busy !== null || start.error !== null);
  const openShifts = () => void navigate(projectTabPath(projectId, "shifts"));
  if (unwatched !== null) return <StartedUnwatched projectId={projectId} started={unwatched} onDone={openShifts} />;
  if (movedOn) {
    return start.error === null ? (
      <StateView state={{ kind: "loading" }} />
    ) : (
      <Stack gap="sm" align="flex-start" data-testid="plan-moved-on">
        <PageHeading name={planKey} trail={trail} />
        <Text size="sm">{t("start.movedOn")}</Text>
        <StateView state={{ kind: "failed", message: start.error }} />
        <Button onClick={openShifts}>{t("start.openShifts")}</Button>
      </Stack>
    );
  }

  return (
    <QueryState isPending={plan.isPending} error={plan.error} hasData={plan.data !== undefined} onRetry={() => void plan.refetch()}>
      {plan.data !== undefined && (
        <PlanInHandProvider value={{ projectId, plan: plan.data.plan, agents: assigned.data?.agents, choices: roleChoices }}>
        <Stack gap="lg">
          <PageHeading name={plan.data.plan.name} trail={trail} />
          <PageAction label={tCommon("record.full")} icon={<IconArrowsMaximize size={16} />} onClick={() => { setFullView(true); }} />
          <ManagePlan projectId={projectId} plan={plan.data.plan} />
          <StartDialog
            projectId={projectId}
            opened={starting}
            onClose={() => { setStarting(false); }}
            plan={plan.data.plan}
            planSeat={mainOf(plan.data.plan, assigned.data?.agents)}
            onPick={pickLine}
            choices={startChoices}
            busy={start.busy !== null}
            error={start.error}
            untrusted={start.code === SHIFT_ERROR_CODES.folderUntrusted}
            onStart={(args) => { void start.click("plan.start", args).then((ran) => { if (!ran) void plan.refetch(); else if (!startedUnwatched.current) openShifts(); }); }}
          />
          <InPageBar slot="primary">
            <Group gap="xs" wrap="nowrap">
              <Button component={Link} to={schedulePlanPath(projectId, plan.data.plan.name)} size="sm" radius="xl" variant="default" leftSection={<IconCalendarTime size={16} />}>
                {t("start.schedule")}
              </Button>
              <PrimaryButton label={t("start.label")} icon={<IconPlayerPlay size={16} />} onClick={() => { setStarting(true); }} />
            </Group>
          </InPageBar>
          <Group gap="lg" align="center">
            <AssignedAgents assigned={plan.data.plan.assigned} />
            {plan.data.plan.path !== null && <OpenFileLink projectId={projectId} path={plan.data.plan.path} />}
          </Group>
          {assigned.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void assigned.refetch() }} />}
          <ProblemsSection misread={assigned.data?.misread ?? []} onPick={pickLine} />
          <ViewSwitch label={plan.data.plan.name} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`views.${value}`), icon: VIEW_ICONS[value] }))} />
          <Part shown={view === VIEWS.items}>
            <PlanLacks projectId={projectId} plan={plan.data.plan} onPick={pick} />
            <Section title={t("items")}>
              {items.map((item) => (
                <PlanItemCard key={item.id ?? String(item.number)} item={item} picked={pickedOf(item.number)} suggestion={work.data?.work.suggestions.find((each) => each.item === item.id) ?? null} />
              ))}
              {adding ? (
                <ItemEditor projectId={projectId} planKey={planKey} item={null} fields={plan.data.plan.itemFields} onClose={() => { setAdding(false); }} />
              ) : (
                <Group>
                  <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setAdding(true); }}>
                    {t("edit.add")}
                  </Button>
                </Group>
              )}
            </Section>
          </Part>
          <Part shown={view === VIEWS.team}>
            <Section title={t("team.label")}>
              <QueryState isPending={work.isPending} error={work.error} hasData={work.data !== undefined} onRetry={() => void work.refetch()}>
                {work.data !== undefined && <WhoWorks projectId={projectId} plan={plan.data.plan} work={work.data.work} />}
              </QueryState>
            </Section>
          </Part>
          <Part shown={view === VIEWS.settings}>
            <Section title={t("gates.label")}>
              {editingGates ? (
                <TextEditor projectId={projectId} planKey={planKey} heading={GATES_HEADING} part={sectionOf(plan.data.plan, GATES_HEADING)} commands={plan.data.plan.gates} onClose={() => { setEditingGates(false); }} />
              ) : (
                <Group justify="space-between" wrap="nowrap" align="flex-start">
                  <PlanGates plan={plan.data.plan} />
                  <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} onClick={() => { setEditingGates(true); }}>
                    {t("changeRoles")}
                  </Button>
                </Group>
              )}
            </Section>
            {plan.data.plan.shift !== null && (
              <Section title={t("shift.label")}>
                <ShiftSettings projectId={projectId} planKey={planKey} shift={plan.data.plan.shift} />
              </Section>
            )}
            <Section title={t("rules.label")}>
              <RuleSettings projectId={projectId} place={{ kind: "plan", planKey }} />
            </Section>
            <Section title={t("defaults.label")}>
              <QueryState
                isPending={workers.isPending}
                error={workers.error}
                hasData={workers.data !== undefined}
                onRetry={() => void workers.refetch()}
                skeleton={(
                  <Group grow align="flex-start" aria-busy="true">
                    {Object.values(SEAT_ROLES).map((role) => (
                      <Skeleton key={role} height={88} radius="md" />
                    ))}
                  </Group>
                )}
              >
                {workers.data !== undefined && !changingDefaults && (
                  <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
                    <Group gap="lg" data-testid="project-defaults">
                      {Object.values(SEAT_ROLES).map((role) => {
                        const seat = workers.data.agents[role];
                        return (
                          <Text key={role} size="xs">
                            <Text span size="xs" c="dimmed">
                              {t(`defaults.${role}`)}:
                            </Text>{" "}
                            {seat.host === "" ? t("defaults.notSet") : nameOf({ host: seat.host, ...(seat.model === "" ? {} : { model: seat.model }), ...(seat.effort === "" ? {} : { effort: seat.effort }) })}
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
                      {Object.values(SEAT_ROLES).map((role) => (
                        <RoleDefault key={role} role={role} seat={workers.data.agents[role]} choices={roleChoices[role]} />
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
          </Part>
          <Part shown={view === VIEWS.contract}>
            <Section title={t("contract")}>
              <ContractEditor projectId={projectId} plan={plan.data.plan} />
            </Section>
          </Part>
          <Part shown={view === VIEWS.council}>
            <CouncilsSection projectId={projectId} planKey={planKey} />
            <BoardSection projectId={projectId} planKey={planKey} />
          </Part>
          <RecordReader
            projectId={projectId}
            entries={fullEntries}
            openKey={fullView ? plan.data.plan.key : null}
            onOpen={(key) => { setFullView(key !== null); }}
            surface={READER_SURFACES.full}
          />
        </Stack>
        </PlanInHandProvider>
      )}
    </QueryState>
  );
};
