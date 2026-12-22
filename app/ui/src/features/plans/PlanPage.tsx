import { seatText } from "@contracts/agents";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import type { Assignment, MisreadLine, Plan, PlanAgent, PlanRoles, Seat, SeatRole } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES, SEAT_ROLES } from "@contracts/plans";
import { HTTP_STATUS } from "@contracts/api";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { MODEL_ROLES } from "@contracts/settings";
import { ApiError } from "@shared/api/client";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { schedulePlanPath } from "@shared/schedules/paths";
import { InPageBar, PageAction, PageHeading, PrimaryButton, SecondLink } from "@shared/ui/PageActions";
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
import { useNavigate, useParams } from "react-router";
import { choiceOfSeat, readStartOptions, seatOfChoice, setRoleDefault, startPlan, startSeatOfChoice, usePlan, usePlanAgents, usePlanWork, useWorkers } from "./api";
import { PlanGates, PlanView } from "@shared/records/PlanView";
import { OpenFileLink, READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { BoardSection } from "./board/BoardSection";
import { CouncilsSection } from "./council/CouncilsSection";

import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { PlanInHandProvider } from "./assignments/context";
import { reviewerSaid } from "./assignments/lines";
import { PlanProblems, type ProblemPlace, usePlanProblems } from "./assignments/PlanProblems";
import { seatSaid } from "./assignments/said";
import { seatOfAgent } from "./assignments/use-words";
import { ContractEditor, sectionOf } from "./ContractEditor";
import { ItemEditor } from "./ItemEditor";
import { ManagePlan } from "./ManagePlan";
import { PlanItemCard } from "./PlanItemCard";
import { ProjectDefaults } from "./ProjectDefaults";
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

/** The seat of a call that takes a default off. */
const NO_SEAT = "";

/** A seat with the effort a call gives beside it. */
const withEffort = <T extends Seat>(seat: T, effort: unknown): T => (textArgument(effort) === "" ? seat : { ...seat, effort: textArgument(effort) });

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

/** One plan: its items, who works them, how its shift runs, its contract, planning it together, and starting it. */
export const PlanPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  // The words an agent's fields need, read with the page: asked for later, they would blank it while they load.
  useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const { projectId = "", planKey = "" } = useParams();
  const plan = usePlan(projectId, planKey);
  const trail = useProjectTrail(projectId, "plans");
  const workers = useWorkers(projectId);
  const work = usePlanWork(projectId, planKey);
  const assigned = usePlanAgents(projectId, planKey);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const start = useClick();
  const [unwatched, setUnwatched] = useState<UnwatchedStart | null>(null);
  /** The shift the last start made, once it is watched or the person has read that it is not. */
  const started = useRef<{ readonly shiftId: string; readonly watched: boolean } | null>(null);
  /** The start dialog is open, to confirm the branch and the settings the plan starts with. */
  const [starting, setStarting] = useState(false);
  const [fullView, setFullView] = useState(false);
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
  /** The form for another item is open; null until the person decides, and then a plan with nothing in it opens it. */
  const [adding, setAdding] = useState<boolean | null>(null);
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
        description: "Set the project's default Coordinator, Builder or Reviewer, or take it off.",
        arguments: {
          type: "object",
          properties: {
            role: { type: "string", enum: Object.values(SEAT_ROLES), description: "Which default." },
            seat: { type: "string", enum: [NO_SEAT, ...choiceValues], description: "`host` or `host model <id>`; empty takes the default off." },
            effort: { type: "string", description: "The effort the model works at, of those it takes; left out, the model's own." },
          },
          required: ["role", "seat"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const result = await setRoleDefault(projectId, args.role as SeatRole, withEffort(seatOfChoice(textArgument(args.seat)), args.effort));
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.workers(projectId) });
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
            seat: { type: "string", enum: enumOf(startValues), description: "`host` or `host/connection`, then `model <id>` when chosen." },
            effort: { type: "string", description: "The effort the seat's model works at, of those it takes; left out, the model's own." },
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
        const seat = withEffort(coordinator ?? startSeatOfChoice(named), args.effort);
        const result = await startPlan(projectId, planKey, { seat, branch: textArgument(args.branch) || null, branchInstruction: textArgument(args.branchInstruction), settings: textArgument(args.settings) || null, trustFolder: args.trustFolder === true });
        started.current = { shiftId: result.shiftId, watched: result.unwatched === undefined };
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
  const openShift = (shiftId: string) => void navigate(projectShiftPath(projectId, shiftId));
  if (unwatched !== null) return <StartedUnwatched projectId={projectId} started={unwatched} onDone={() => { openShift(unwatched.shiftId); }} />;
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
            onStart={(args) => { void start.click("plan.start", args).then((ran) => { if (!ran) void plan.refetch(); else if (started.current?.watched === true) openShift(started.current.shiftId); }); }}
          />
          <InPageBar slot="primary">
            <Group gap="xs" wrap="nowrap">
              <SecondLink label={t("start.schedule")} icon={<IconCalendarTime size={16} />} to={schedulePlanPath(projectId, plan.data.plan.name)} />
              <PrimaryButton label={t("start.label")} icon={<IconPlayerPlay size={16} />} onClick={() => { setStarting(true); }} />
            </Group>
          </InPageBar>
          <Group gap="lg" align="center">
            {/* The Coordinator alone is no news: who works says the rest. */}
            {assignedInAll(plan.data.plan.assigned) > 1 && <AssignedAgents assigned={plan.data.plan.assigned} />}
            {plan.data.plan.path !== null && <OpenFileLink projectId={projectId} path={plan.data.plan.path} />}
          </Group>
          {assigned.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void assigned.refetch() }} />}
          <ProblemsSection misread={assigned.data?.misread ?? []} onPick={pickLine} />
          <ViewSwitch label={plan.data.plan.name} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`views.${value}`), icon: VIEW_ICONS[value] }))} />
          <Part shown={view === VIEWS.items}>
            <Section title={t("items")}>
              {items.map((item) => (
                <PlanItemCard key={item.id ?? String(item.number)} item={item} picked={pickedOf(item.number)} suggestion={work.data?.work.suggestions.find((each) => each.item === item.id) ?? null} />
              ))}
              {adding ?? items.length === 0 ? (
                <ItemEditor projectId={projectId} planKey={planKey} item={null} fields={plan.data.plan.itemFields} onClose={() => { setAdding(false); }} />
              ) : (
                <Group>
                  <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setAdding(true); }}>
                    {t("edit.add")}
                  </Button>
                </Group>
              )}
            </Section>
            <PlanLacks projectId={projectId} plan={plan.data.plan} onPick={pick} />
          </Part>
          <Part shown={view === VIEWS.team}>
            <Section title={t("team.label")}>
              <QueryState isPending={work.isPending} error={work.error} hasData={work.data !== undefined} onRetry={() => void work.refetch()}>
                {work.data !== undefined && <WhoWorks projectId={projectId} plan={plan.data.plan} work={work.data.work} />}
              </QueryState>
            </Section>
            <Section title={t("defaults.label")}>
              <ProjectDefaults projectId={projectId} choices={roleChoices} />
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
