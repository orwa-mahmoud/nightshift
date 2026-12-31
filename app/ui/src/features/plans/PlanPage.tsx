import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import type { MisreadLine, PlanOrder, WorkSuggestion } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Skeleton, Stack, Text } from "@mantine/core";
import { isNotThere } from "@shared/api/client";
import { projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { schedulePlanPath } from "@shared/schedules/paths";
import { InPageBar, PageAction, PageHeading, PrimaryButton, SecondLink } from "@shared/ui/PageActions";
import { InReadyProject } from "@shared/projects/InReadyProject";
import { useProjectTrail } from "@shared/projects/project-trail";
import { Section, SectionLabel } from "@shared/ui/Section";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { useShown } from "@shared/hooks/use-shown";
import { useSteady } from "@shared/hooks/use-steady";
import { IconAdjustments, IconArrowsMaximize, IconCalendarTime, IconFileText, IconListCheck, IconMessages, IconPlayerPlay } from "@tabler/icons-react";
import { freshPage } from "@shared/ui/fresh-page";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { usePlan, usePlanAgents, usePlanWork } from "./api";
import { OldCopies } from "@shared/profiles/OldCopies";
import { PlanView } from "@shared/records/PlanView";
import { OpenFileLink, READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { BoardSection } from "./board/BoardSection";
import { CouncilsSection } from "./council/CouncilsSection";

import { planEdited, PlanInHandProvider } from "./assignments/context";
import { agentPartOf } from "./assignments/ItemAgents";
import { PlanProblems, type ProblemPlace, usePlanProblems } from "./assignments/PlanProblems";
import { planSeatOf } from "./assignments/start-seat";
import { ContractEditor } from "@shared/contract/ContractEditor";
import { EVERY_PARTS, everyPartOf } from "@shared/team/every-parts";
import { EveryItem } from "./EveryItem";
import { ManagePlan } from "./ManagePlan";
import { PlanGone } from "./PlanGone";
import { type Picked, PlanItems } from "./PlanItems";
import { PlanLacks, type PlanPart } from "./PlanLacks";
import { StartDialog } from "./StartDialog";
import { PlanSettings } from "./PlanSettings";
import { useSetDefaultAction } from "./use-default-seat";
import { useRoleChoices } from "@shared/team/use-role-choices";
import { usePlanStart } from "./use-plan-start";
import { StartedUnwatched } from "./StartedUnwatched";
import { TalkItThrough } from "./TalkItThrough";
import { TABS, usePlanView, VIEWS } from "./views";
import { WhoWorksLine } from "./WhoWorks";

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

const VIEW_ICON = 14;
const VIEW_ICONS: Readonly<Record<(typeof TABS)[number], ReactNode>> = {
  [VIEWS.items]: <IconListCheck size={VIEW_ICON} />,
  [VIEWS.settings]: <IconAdjustments size={VIEW_ICON} />,
  [VIEWS.contract]: <IconFileText size={VIEW_ICON} />,
};

const NO_SUGGESTIONS: readonly WorkSuggestion[] = [];
const NO_ORDER: PlanOrder["items"] = [];
/** The height of a low line, held while what it says is read. */
const LINE_HEIGHT = 46;

/** One part of the page. A part not shown stays, so its actions and what was typed in it do. */
const Part = ({ shown, children }: Readonly<{ shown: boolean; children: ReactNode }>) => (
  <div hidden={!shown}>
    <Stack gap="lg">{children}</Stack>
  </div>
);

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
  const shown = plan.data?.plan;
  const planSeat = planSeatOf(shown, assigned.data?.agents);
  const { roleChoices, startChoices, defaultSeats } = useRoleChoices(projectId, shown, assigned.data?.agents);
  // The same until the plan or its agents change, so opening a form on the page leaves its items as they are drawn.
  const inHand = useSteady(shown === undefined ? null : { projectId, plan: shown, agents: assigned.data?.agents, choices: roleChoices });
  const start = usePlanStart({ projectId, planKey, plan: shown, planSeat, startSeats: startChoices.map((choice) => choice.value) });
  useSetDefaultAction(projectId, defaultSeats);
  /** What a click on the list of what is missing opens: an item's part, or a line that holds for every item. */
  const [picked, setPicked] = useState<Picked | null>(null);
  const [view, show] = usePlanView();
  const pick = (place: PlanPart) => {
    show(VIEWS.items);
    setPicked((before) => ({ place, ask: (before?.ask ?? 0) + 1 }));
  };
  const openGates = useCallback(() => { setPicked((before) => ({ place: { every: EVERY_PARTS.gates }, ask: (before?.ask ?? 0) + 1 })); }, []);
  /** Shows where a problem is settled: on its item, or above the items for the whole plan. */
  const pickLine = (line: ProblemPlace) => {
    setStarting(false);
    if ("repositories" in line) pick({ item: line.repositories, part: "repositories" });
    else if ("item" in line && line.item !== null) pick({ item: line.item, part: agentPartOf(line.place) });
    else pick({ every: everyPartOf(line.place) });
  };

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
              <SecondLink label={t("views.council")} icon={<IconMessages size={16} />} to={`?${new URLSearchParams({ part: VIEWS.council }).toString()}`} />
              <SecondLink label={t("start.schedule")} icon={<IconCalendarTime size={16} />} to={schedulePlanPath(projectId, plan.data.plan.name)} />
              <PrimaryButton label={t("start.label")} icon={<IconPlayerPlay size={16} />} onClick={() => { setStarting(true); }} />
            </Group>
          </InPageBar>
          {assigned.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void assigned.refetch() }} />}
          <ProblemsSection misread={assigned.data?.misread ?? []} onPick={pickLine} />
          {plan.data.plan.profileChanged === true && plan.data.plan.profile != null && <OldCopies projectId={projectId} profile={plan.data.plan.profile} ofPlan />}
          <ViewSwitch label={plan.data.plan.name} value={view} onChange={show} options={TABS.map((value) => ({ value, label: t(`views.${value}`), icon: VIEW_ICONS[value] }))} />
          <Part shown={view === VIEWS.items}>
            <QueryState isPending={work.isPending} error={work.error} hasData={work.data !== undefined} onRetry={() => void work.refetch()} skeleton={<Skeleton height={LINE_HEIGHT} radius="lg" />}>
              {work.data !== undefined && <WhoWorksLine projectId={projectId} plan={plan.data.plan} work={work.data.work} onNameFiles={(item) => { pick({ item, part: "touches" }); }} />}
            </QueryState>
            <PlanLacks projectId={projectId} plan={plan.data.plan} onPick={pick} />
            <EveryItem picked={picked !== null && "every" in picked.place ? { part: picked.place.every, ask: picked.ask } : null} />
            <PlanItems picked={picked} suggestions={work.data?.work.suggestions ?? NO_SUGGESTIONS} order={work.data?.work.order.items ?? NO_ORDER} onGates={openGates} />
          </Part>
          <Part shown={view === VIEWS.settings}>
            <PlanSettings projectId={projectId} planKey={planKey} held={plan.data.plan.profile ?? null} choices={roleChoices} />
          </Part>
          <Part shown={view === VIEWS.contract}>
            <Section>
              <Group justify="space-between" gap="xs">
                <SectionLabel>{t("contract")}</SectionLabel>
                {plan.data.plan.path !== null && <OpenFileLink projectId={projectId} path={plan.data.plan.path} />}
              </Group>
              <ContractEditor list={planEdited(projectId, planKey)} opening={plan.data.plan.opening} sections={plan.data.plan.sections} />
            </Section>
          </Part>
          <Part shown={view === VIEWS.council}>
            <TalkItThrough projectId={projectId} plan={plan.data.plan} />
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
