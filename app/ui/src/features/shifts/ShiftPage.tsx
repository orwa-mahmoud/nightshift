import { SHIFT_PLACES, SHIFT_STATES, SHIFT_WATCH, type ShiftDetail } from "@contracts/shifts";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { isNotThere } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PageHeading } from "@shared/ui/PageActions";
import { useShiftTrail } from "./shift-trail";
import { IconAdjustments, IconBug, IconChecklist, IconDeviceDesktopAnalytics, IconFileText, IconGavel, IconGitCompare, IconLayoutGrid, IconPaperclip, IconReceipt, IconTimelineEvent } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate, useParams } from "react-router";
import { useViewParam } from "@shared/hooks/use-view-param";
import { FormsGoWith, GONE_WITH } from "@shared/ui/held-words";
import { SectionBar } from "@shared/ui/SectionBar";
import { StayedWorktrees } from "@shared/worktrees/StayedWorktrees";
import { projectShiftPath, projectTabPath, SETTING_PARAM, SHIFT_SECTION_PARAM } from "@shared/project-tabs";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { useComputerUse, useShift, useTimeline } from "./api";
import { neverWorked } from "./shift-insights";
import { CarriedWork } from "./CarriedWork";
import { BroughtBack } from "./BroughtBack";
import { Deadline } from "./Deadline";
import { DamagedShift } from "./DamagedShift";
import { DesertedShift } from "./DesertedShift";
import { EvidenceMissing } from "./EvidenceMissing";
import type { FindingGroup } from "./findings";
import { FloorButton } from "./FloorButton";
import { ArchiveShift } from "./ArchiveShift";
import { RunningNow } from "./RunningNow";
import { PausedShift } from "./PausedShift";
import { PauseHistory } from "./PauseHistory";
import { PausedActions } from "./PausedMenu";
import { useDeleting } from "./DeleteShift";
import { useItemMarks } from "./ItemMark";
import { StandingBadge } from "./shift-list";
import { isOver } from "@shared/shifts/standing";
import { WaitingChanges } from "./WaitingChanges";
import { ShiftGone } from "./ShiftGone";
import { ShiftHero } from "./ShiftHero";
import { StoppingShift } from "./StoppingShift";
import { ShiftActions } from "./shift-panels";
import { type LogRecord, LogReader } from "./shift-records";
import { ITEM_TABS, itemOfDecisions, type OpensItem } from "./item-records";
import { OPEN_KINDS, openedByReceipt, type OpenRecord, ShiftReader } from "./ShiftReader";
import { FindingsDialog, ShiftReviewCard } from "./shift-review";
import { useShiftDecisions } from "./shift-decisions";
import { DECISION_STATES } from "@contracts/plans";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import { Unwatched } from "@shared/shifts/Unwatched";
import { SECTIONS, type ShiftSection } from "./shift-sections";
import { useShiftPageActions } from "./use-shift-page-actions";
import { ShiftSectionView } from "./ShiftSectionView";
import { useShiftNight } from "./use-shift-night";
import layout from "./shift-layout.module.css";
import { plainWords } from "@shared/markdown/parse";

const SECTION_ICONS: Readonly<Record<ShiftSection, ReactNode>> = {
  [SECTIONS.items]: <IconLayoutGrid size={16} />,
  [SECTIONS.timeline]: <IconTimelineEvent size={16} />,
  [SECTIONS.decisions]: <IconGavel size={16} />,
  [SECTIONS.receipts]: <IconReceipt size={16} />,
  [SECTIONS.evidence]: <IconPaperclip size={16} />,
  [SECTIONS.gates]: <IconChecklist size={16} />,
  [SECTIONS.changes]: <IconGitCompare size={16} />,
  [SECTIONS.computer]: <IconDeviceDesktopAnalytics size={16} />,
  [SECTIONS.findings]: <IconBug size={16} />,
  [SECTIONS.log]: <IconFileText size={16} />,
  [SECTIONS.settings]: <IconAdjustments size={16} />,
};

/** What decides which parts the page of a shift has. */
const standingFacts = (shift: ShiftDetail) => ({
  /** An agent has the one item its shift gave it, and works under its shift's settings. */
  ofAgent: shift.parentId !== null,
  over: isOver(shift),
  /** What a shift uses of the computer is counted for all its agents together, once one has worked. */
  worked: shift.parentId === null && !neverWorked(shift),
  hasEvidence: shift.evidence.length > 0,
});
const UNREAD: ReturnType<typeof standingFacts> = { ofAgent: false, over: false, worked: false, hasEvidence: false };

/**
 * One shift: its name and state, then the night at a glance (items done, the time it took, who worked
 * it) and its summary (what failed, what waits, what to read first), then one section at a time: its
 * items, moments, decisions, receipts, evidence, gates, changes, use of the computer, findings and log. An item opens filling the screen with all that is recorded of it, a waiting decision as a dialog.
 */
export const ShiftPage = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { projectId = "", shiftId = "" } = useParams();
  const navigate = useNavigate();
  const { search } = useLocation();
  const floorPath = fillPath(SHIFTS_PAGE_PATHS.floor, { projectId, shiftId });
  const shift = useShift(projectId, shiftId);
  const trail = useShiftTrail(projectId, shift.data?.place);
  const timeline = useTimeline(projectId, shiftId);
  const { ofAgent, over, worked, hasEvidence } = shift.data === undefined ? UNREAD : standingFacts(shift.data);
  const computer = useComputerUse(projectId, shiftId, { enabled: worked, live: shift.data?.state === SHIFT_STATES.armed });
  const hasComputer = worked && computer.data !== null;
  const sections = useMemo(
    () => Object.values(SECTIONS).filter((each) => !(ofAgent && each === SECTIONS.items) && !(ofAgent && each === SECTIONS.settings) && (hasComputer || each !== SECTIONS.computer) && (hasEvidence || each !== SECTIONS.evidence)),
    [ofAgent, hasComputer, hasEvidence],
  );
  const [section, show] = useViewParam<ShiftSection>(SHIFT_SECTION_PARAM, sections, SETTING_PARAM);
  // What is open belongs to the shift it was opened in: another shift starts with nothing open.
  const [opened, setOpened] = useState<{ readonly shiftId: string; readonly record: OpenRecord | null; readonly log: LogRecord | null }>({ shiftId, record: null, log: null });
  const here = opened.shiftId === shiftId ? opened : { shiftId, record: null, log: null };
  const { opened: openedDecision, openCard, openFull, onOpen: onOpenDecision } = useOpenedDecision(`${projectId}/${shiftId}`);
  const openRecord = useCallback((record: OpenRecord | null) => {
    setOpened({ shiftId, record, log: null });
    onOpenDecision(null);
  }, [shiftId, onOpenDecision]);
  const current = shift.data;
  const openReceipt = useCallback((id: string) => { if (current !== undefined) openRecord(openedByReceipt(current, id)); }, [current, openRecord]);
  const openItem = useCallback<OpensItem>((id, tab) => { openRecord({ kind: OPEN_KINDS.item, id, tab }); }, [openRecord]);
  const setLog = useCallback((log: LogRecord | null) => { setOpened({ shiftId, record: null, log }); }, [shiftId]);
  // The review list opened last; null until one is.
  const [listed, setListed] = useState<{ readonly shiftId: string; readonly kind: FindingGroup | null } | null>(null);
  const listedHere = listed?.shiftId === shiftId ? listed : null;
  const listHeading = useRef<HTMLDivElement>(null);
  const receiptIds = shift.data?.receipts.map((receipt) => receipt.id) ?? [];
  useShiftPageActions({ projectId, shiftId, floorPath, isRead: shift.data !== undefined, sections, show, receiptIds, openReceipt, hasComputer });
  // A refresh that is still answering for the shift just left never shows under this shift's address.
  const data = shift.data?.id === shiftId ? shift.data : undefined;
  useItemMarks(projectId, data);
  const deleting = useDeleting(projectId, () => { void navigate(projectTabPath(projectId, "shifts"), { replace: true }); });
  /** The shift whose archiving is being asked about. */
  const [archiving, setArchiving] = useState<string | null>(null);
  const night = useShiftNight(data, timeline.data);
  const { now, pace, cast, work } = night;
  const decisions = useShiftDecisions(projectId, data, night.own);
  /** Opens a decision over the page, or where it waits for its answer when it moved to the project. */
  const openOr = (open: OpensDecision): OpensDecision => (decision, answer) => {
    const movedTo = decisions.moved.get(decision.id);
    if (movedTo === undefined) open(decision, answer);
    else void navigate(movedTo);
  };
  const openDecision = openOr(openCard);
  const itemOfDecision = useMemo(() => (data === undefined ? new Map<string, string>() : itemOfDecisions(data, night.own, decisions.decisions)), [data, night.own, decisions.decisions]);
  /** Opens a decision from the page's own lists: one that waits, to be answered; one that is answered, with its item. */
  const showDecision: OpensDecision = (decision, answer) => {
    const itemId = itemOfDecision.get(decision.id);
    if (decision.state === DECISION_STATES.open || answer !== undefined || itemId === undefined) openDecision(decision, answer);
    else openItem(itemId, ITEM_TABS.decisions);
  };
  const itemOf = useCallback((decision: ProjectDecision) => {
    const itemId = itemOfDecision.get(decision.id);
    return itemId === undefined ? undefined : () => { openItem(itemId, ITEM_TABS.plan); };
  }, [itemOfDecision, openItem]);
  const openDecisionFull = openOr(openFull);
  // An earlier id of a filed shift answers with the one it has now, and the address follows it.
  const movedTo = shift.data !== undefined && !shift.isPlaceholderData && data === undefined ? shift.data.id : null;
  useEffect(() => {
    if (movedTo !== null) void navigate({ pathname: projectShiftPath(projectId, movedTo), search }, { replace: true });
  }, [movedTo, projectId, navigate, search]);
  const letGo = useNamedRecord((kind, id) => {
    if (data === undefined) return NAMED.unread;
    if (kind === DESTINATION_KINDS.item) {
      if (!data.items.some((item) => item.id === id)) return NAMED.unread;
      openItem(id, ITEM_TABS.plan);
      return NAMED.opened;
    }
    if (kind !== DESTINATION_KINDS.receipt) return NAMED.unread;
    if (!data.receipts.some((receipt) => receipt.id === id)) return shift.isFetching ? NAMED.unread : NAMED.gone;
    openReceipt(id);
    return NAMED.opened;
  });
  const sectionLabels: Readonly<Record<ShiftSection, string>> = {
    [SECTIONS.items]: t("sections.items"),
    [SECTIONS.timeline]: t("tabs.timeline"),
    [SECTIONS.decisions]: t("tabs.decisions"),
    [SECTIONS.receipts]: t("sections.receipts"),
    [SECTIONS.evidence]: t("sections.evidence"),
    [SECTIONS.gates]: t("sections.gates"),
    [SECTIONS.changes]: t("sections.changes"),
    [SECTIONS.computer]: t("sections.computer"),
    [SECTIONS.findings]: t("sections.snags"),
    [SECTIONS.log]: t("sections.log"),
    [SECTIONS.settings]: t("sections.settings"),
  };
  /** The sections that say how many in them wait for the person. */
  const openIn: Readonly<Partial<Record<ShiftSection, number>>> = { [SECTIONS.decisions]: data?.waits?.decisions ?? 0, [SECTIONS.findings]: data?.waits?.findings ?? 0 };
  // A shift that is being deleted is gone before the answer says so: the page stands until it goes on to the project's shifts.
  const isLeaving = isNotThere(shift.error) && deleting.isAsking;
  if (isNotThere(shift.error) && !isLeaving) return <ShiftGone projectId={projectId} shiftId={shiftId} />;
  return (
    <QueryState isPending={shift.isPending || (shift.data !== undefined && data === undefined)} error={isLeaving ? null : shift.error} hasData={data !== undefined} onRetry={() => void shift.refetch()}>
      {data !== undefined && (
        <Stack gap="lg" data-testid="shift-page" data-shift={data.id} {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.shift, data.id) }}>
          <PageHeading
            name={plainWords(data.title)}
            trail={trail}
            status={<StandingBadge shift={data} />}
          />
          <PausedActions shift={data} onArchive={() => { setArchiving(shiftId); }} onDelete={() => { deleting.ask(data); }} />
          <NamedRecordGone letGo={letGo} />
          <FloorButton onClick={() => void navigate(floorPath)} />
          <ShiftHero projectId={projectId} shift={data} pace={pace} work={work} cast={cast} now={now} />
          <div className={layout.split}>
            {/* What holds the shift until the person acts. */}
            <div className={layout.needs}>
              <DamagedShift projectId={projectId} shift={data} />
              <DesertedShift shift={data} />
              {data.watch === SHIFT_WATCH.unwatched && data.gone === undefined && <Unwatched projectId={projectId} shiftId={data.id} />}
              <StoppingShift projectId={projectId} shift={data} />
              <PausedShift projectId={projectId} shift={data} />
              <EvidenceMissing shift={data} />
              <WaitingChanges shift={data} projectId={projectId} />
            </div>
            <Stack gap="lg" className={layout.main}>
              <SectionBar label={plainWords(data.title)} value={section} onChange={show} options={sections.map((value) => ({ value, label: sectionLabels[value], icon: SECTION_ICONS[value], open: openIn[value] }))}>
                <ShiftSectionView
                  section={section}
                  projectId={projectId}
                  shift={data}
                  night={night}
                  timeline={timeline}
                  computer={computer}
                  decisions={decisions}
                  onOpenItem={openItem}
                  onOpenReceipt={openReceipt}
                  onOpenLog={setLog}
                  onOpenDecision={showDecision}
                  onFullDecision={openDecisionFull}
                />
              </SectionBar>
            </Stack>
            <FormsGoWith value={GONE_WITH.page}>
              <aside className={layout.aside}>
                <BroughtBack shift={data} />
                <Deadline shift={data} />
                {/* What a person can say to a running shift stands before what it has done so far; once it is over, what it did comes first. */}
                {!over && <ShiftActions shift={data} projectId={projectId} work={work} />}
                {data.place !== SHIFT_PLACES.filed && <RunningNow projectId={projectId} shift={data} />}
                {/* Nothing to review, no review; one whose list was opened stays, so the focus can return to it once its last card is gone. */}
                {(data.review.findings.length > 0 || data.review.first.length > 0 || listedHere !== null) && <ShiftReviewCard projectId={projectId} shift={data} onOpenReceipt={openReceipt} onList={(kind) => { setListed({ shiftId, kind }); }} />}
                {over && <ShiftActions shift={data} projectId={projectId} work={work} />}
                <CarriedWork projectId={projectId} carried={data.carried} />
                {data.place === SHIFT_PLACES.filed && <StayedWorktrees projectId={projectId} shiftIds={[data.id]} />}
                <ArchiveShift projectId={projectId} shift={data} work={work} asking={archiving === data.id} onAsking={(asking) => { setArchiving(asking ? data.id : null); }} />
                <PauseHistory history={data.history} />
              </aside>
            </FormsGoWith>
          </div>
          {deleting.dialog}
          <FormsGoWith value={GONE_WITH.page}>
            <FindingsDialog
              shift={data}
              kind={listedHere?.kind ?? null}
              onClose={() => { setListed({ shiftId, kind: null }); }}
              projectId={projectId}
              decisions={decisions}
              onOpenReceipt={openReceipt}
              onOpenItem={openItem}
              onOpenDecision={openDecision}
              onFullDecision={openDecisionFull}
              listHeading={listHeading}
            />
            <ShiftReader projectId={projectId} shift={data} timeline={timeline.data} decisions={decisions} itemOfDecision={itemOfDecision} onOpenReceipt={openReceipt} onOpenDecision={openDecision} onFullDecision={openDecisionFull} open={here.record} onOpen={openRecord} />
            <LogReader projectId={projectId} shift={data} open={here.log} onOpen={setLog} />
            <DecisionReader decisions={decisions.decisions.filter(({ id }) => !decisions.moved.has(id))} {...openedDecision} onOpen={onOpenDecision} focusInstead={() => listHeading.current} itemOf={itemOf} />
          </FormsGoWith>
        </Stack>
      )}
    </QueryState>
  );
};
