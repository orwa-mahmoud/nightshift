import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import type { MisreadLine, Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { isNotThere } from "@shared/api/client";
import { projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { schedulePlanPath } from "@shared/schedules/paths";
import { InPageBar, PageAction, PageHeading, PrimaryButton, SecondLink } from "@shared/ui/PageActions";
import { InReadyProject } from "@shared/projects/InReadyProject";
import { useProjectTrail } from "@shared/projects/project-trail";
import { Section } from "@shared/ui/Section";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { useShown } from "@shared/hooks/use-shown";
import { useSteady } from "@shared/hooks/use-steady";
import { useViewParam } from "@shared/hooks/use-view-param";
import { IconAdjustments, IconArrowsMaximize, IconCalendarTime, IconFileText, IconListCheck, IconMessages, IconPlayerPlay, IconPlus, IconUsers } from "@tabler/icons-react";
import { freshPage } from "@shared/ui/fresh-page";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { usePlan, usePlanAgents, usePlanWork } from "./api";
import { PlanView } from "@shared/records/PlanView";
import { OpenFileLink, READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { BoardSection } from "./board/BoardSection";
import { CouncilsSection } from "./council/CouncilsSection";

import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { PlanInHandProvider } from "./assignments/context";
import { PlanProblems, type ProblemPlace, usePlanProblems } from "./assignments/PlanProblems";
import { planSeatOf } from "./assignments/start-seat";
import { ContractEditor } from "./ContractEditor";
import { ItemEditor } from "./ItemEditor";
import { ManagePlan } from "./ManagePlan";
import { PlanGone } from "./PlanGone";
import { PlanItemCard } from "./PlanItemCard";
import { ProjectDefaults } from "./ProjectDefaults";
import { PlanLacks, type PlanPart } from "./PlanLacks";
import { StartDialog } from "./StartDialog";
import { PlanSettings } from "./PlanSettings";
import { useSetDefaultAction } from "./use-default-seat";
import { usePlanChoices } from "./use-plan-choices";
import { usePlanStart } from "./use-plan-start";
import { StartedUnwatched } from "./StartedUnwatched";
import { WhoWorks } from "./WhoWorks";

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

/** The button that adds an item, or the form that writes it. */
const AddItem = ({ projectId, planKey, plan, open, onOpen }: Readonly<{ projectId: string; planKey: string; plan: Plan; open: boolean; onOpen: (open: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const addButton = useOpenerFocus(open);
  if (open) return <ItemEditor projectId={projectId} planKey={planKey} item={null} fields={plan.itemFields} onClose={() => { onOpen(false); }} />;
  return (
    <Group>
      <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { onOpen(true); }}>
        {t("edit.add")}
      </Button>
    </Group>
  );
};

/** One plan: its items, who works them, how its shift runs, its contract, planning it together, and starting it. */
const OnePlan = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  // The words an agent's fields need, read with the page: asked for later, they would blank it while they load.
  useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const { projectId = "", planKey = "" } = useParams();
  const plan = usePlan(projectId, planKey);
  const trail = useProjectTrail(projectId, "plans");
  const work = usePlanWork(projectId, planKey);
  const assigned = usePlanAgents(projectId, planKey);
  const navigate = useNavigate();
  const isShown = useShown();
  /** The start dialog is open, to confirm the branch and the settings the plan starts with. */
  const [starting, setStarting] = useState(false);
  const [fullView, setFullView] = useState(false);
  const items = plan.data?.plan.items ?? [];
  const shown = plan.data?.plan;
  const planSeat = planSeatOf(shown, assigned.data?.agents);
  const { roleChoices, startChoices, defaultSeats } = usePlanChoices(projectId, shown, assigned.data?.agents);
  // The same until the plan or its agents change, so opening a form on the page leaves its items as they are drawn.
  const inHand = useSteady(shown === undefined ? null : { projectId, plan: shown, agents: assigned.data?.agents, choices: roleChoices });
  const start = usePlanStart({ projectId, planKey, plan: shown, planSeat, startSeats: startChoices.map((choice) => choice.value) });
  useSetDefaultAction(projectId, defaultSeats);
  /** What a click on the list of what is missing opens: an item's part, or the gates. */
  const [picked, setPicked] = useState<{ readonly place: PlanPart; readonly ask: number } | null>(null);
  /** The form for another item is open; null until the person decides, and then a plan with nothing in it opens it. */
  const [adding, setAdding] = useState<boolean | null>(null);
  // It opens once and stays: an item added elsewhere meanwhile must not take away what is being typed.
  if (shown?.items.length === 0 && adding === null) setAdding(true);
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

  const fullEntries = shown === undefined ? [] : [{ key: shown.key, title: shown.name, filePath: shown.path, render: () => <PlanView plan={shown} /> }];

  // A start moves the plan into its shift before the agent is up, so the plan can be gone while the window still waits, or has why the agent did not start.
  const isGone = isNotThere(plan.error);
  const movedOn = isGone && (start.busy !== null || start.error !== null);
  const openShifts = () => void navigate(projectTabPath(projectId, "shifts"));
  const openShift = (shiftId: string) => void navigate(projectShiftPath(projectId, shiftId));
  const begin = async (args: Readonly<Record<string, unknown>>) => {
    const started = await start.begin(args);
    // An agent takes a while to come up, and the person may have gone on meanwhile.
    if (!isShown()) return;
    if (started === null) void plan.refetch();
    else if (started.watched) openShift(started.shiftId);
  };
  const { unwatched } = start;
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
  if (isGone) return <InReadyProject projectId={projectId}><PlanGone projectId={projectId} planKey={planKey} /></InReadyProject>;

  return (
    <QueryState isPending={plan.isPending} error={plan.error} hasData={plan.data !== undefined} onRetry={() => void plan.refetch()}>
      {plan.data !== undefined && (
        <PlanInHandProvider value={inHand}>
        <Stack gap="lg">
          <PageHeading name={plan.data.plan.name} trail={trail} />
          <PageAction label={tCommon("record.full")} icon={<IconArrowsMaximize size={16} />} onClick={() => { setFullView(true); }} />
          <ManagePlan projectId={projectId} plan={plan.data.plan} />
          <StartDialog
            projectId={projectId}
            opened={starting}
            onClose={() => { setStarting(false); }}
            plan={plan.data.plan}
            planSeat={planSeat}
            onPick={pickLine}
            choices={startChoices}
            busy={start.busy !== null}
            error={start.error}
            untrusted={start.code === SHIFT_ERROR_CODES.folderUntrusted}
            onStart={(args) => { void begin(args); }}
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
              <AddItem projectId={projectId} planKey={planKey} plan={plan.data.plan} open={adding === true} onOpen={setAdding} />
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
            <PlanSettings projectId={projectId} planKey={planKey} plan={plan.data.plan} editingGates={editingGates} onEditGates={setEditingGates} />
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

/** The page of the plan the address names. */
export const PlanPage = freshPage(OnePlan);
