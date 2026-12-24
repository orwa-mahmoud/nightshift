import type { ReceiptDocument, ShiftDiffResponse } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { DIFF_PROBLEMS, SHIFT_PATHS, SHIFT_STATES, SHIFT_WATCH } from "@contracts/shifts";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import { useNamedRecord } from "@shared/delegation/use-named-record";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { MINUTE_MS } from "@core/time";
import { Code, Group, ScrollArea, Stack, Text } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { enumOf, optionalWholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { IconAdjustments, IconArrowsMaximize, IconBug, IconChecklist, IconDeviceDesktopAnalytics, IconFileText, IconGavel, IconGitCompare, IconLayoutGrid, IconReceipt, IconTimelineEvent } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate, useParams, useSearchParams } from "react-router";
import { useNow } from "@shared/hooks/use-now";
import { useViewParam } from "@shared/hooks/use-view-param";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { projectShiftPath, SETTING_PARAM, SHIFT_SECTION_PARAM, SHIFT_SECTIONS } from "@shared/project-tabs";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { readComputerUse, useComputerUse, useShift, useShiftDiff, useTimeline } from "./api";
import { countedTo, momentsOfAgent, neverWorked, paceOf, paceOfAgent } from "./shift-insights";
import { atWork } from "./at-work";
import { CarriedWork } from "./CarriedWork";
import { Competitions } from "./Competitions";
import { ComputerUsePanel } from "./ComputerUsePanel";
import { castOf } from "./floor/cast";
import { useCastSeats } from "./floor/characters";
import { BroughtBack } from "./BroughtBack";
import { Deadline } from "./Deadline";
import { DamagedShift } from "./DamagedShift";
import { DesertedShift } from "./DesertedShift";
import { EvidenceMissing } from "./EvidenceMissing";
import type { FindingGroup } from "./findings";
import { FloorButton } from "./FloorButton";
import { ArchiveShift } from "./ArchiveShift";
import { ElsewhereShift } from "./ElsewhereShift";
import { PausedShift } from "./PausedShift";
import { PauseHistory } from "./PauseHistory";
import { AgentLine } from "./AgentLine";
import { StandingBadge } from "./shift-list";
import { isOver } from "@shared/shifts/standing";
import { WaitingChanges } from "./WaitingChanges";
import { ItemCards, Moments, ShiftHero, ShiftMeta } from "./shift-overview";
import { ShiftActions } from "./shift-panels";
import { LOG_RECORDS, type LogRecord, LogReader, ReceiptList, ReceiptReader, Snags } from "./shift-records";
import { FindingsDialog, ShiftReviewCard } from "./shift-review";
import { ShiftDecisionCards, ShiftNotices, useShiftDecisions } from "./shift-decisions";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import { EvidenceImage } from "@shared/records/EvidenceImage";
import { CheckingLine } from "./CheckingLine";
import { GateHistory } from "@shared/records/GateChecks";
import { receiptImageUrl } from "@shared/records/paths";
import { OpenFileLink } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { Unwatched } from "@shared/shifts/Unwatched";
import { Section } from "@shared/ui/Section";
import { RuleSettings } from "@shared/settings/RuleSettings";
import layout from "./shift-layout.module.css";

/** How much of a patch an agent reads back from shift.diff at a time when it names no length, so a large change does not flood its context; it reads on from `next`. */
const AGENT_PATCH_CHARS = 20_000;

const NO_SEATS: TimelineResponse["seats"] = [];

/** The shift's timeline the plugin draws in the shift's receipts folder. */
const TIMELINE_IMAGE = "timeline.svg";

const SECTIONS = { items: "items", timeline: "timeline", decisions: "decisions", receipts: "receipts", gates: "gates", changes: "changes", computer: SHIFT_SECTIONS.computer, findings: "findings", log: "log", settings: SHIFT_SECTIONS.settings } as const;
type ShiftSection = (typeof SECTIONS)[keyof typeof SECTIONS];
const SECTION_ICONS: Readonly<Record<ShiftSection, ReactNode>> = {
  [SECTIONS.items]: <IconLayoutGrid size={16} />,
  [SECTIONS.timeline]: <IconTimelineEvent size={16} />,
  [SECTIONS.decisions]: <IconGavel size={16} />,
  [SECTIONS.receipts]: <IconReceipt size={16} />,
  [SECTIONS.gates]: <IconChecklist size={16} />,
  [SECTIONS.changes]: <IconGitCompare size={16} />,
  [SECTIONS.computer]: <IconDeviceDesktopAnalytics size={16} />,
  [SECTIONS.findings]: <IconBug size={16} />,
  [SECTIONS.log]: <IconFileText size={16} />,
  [SECTIONS.settings]: <IconAdjustments size={16} />,
};

/** What the shift changed on its branch, read from Git when the person or an agent asks for it. */
const Changes = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const diff = useShiftDiff(projectId, shiftId);
  const written = usePathInWords();
  const data = diff.data;
  return (
    <QueryState isPending={diff.isPending} error={diff.error} hasData={diff.data !== undefined} onRetry={() => void diff.refetch()}>
      {data?.problem?.kind === DIFF_PROBLEMS.noBranch && (
        <Text size="sm" c="dimmed">
          {t("changes.noBranch")}
        </Text>
      )}
      {data?.problem?.kind === DIFF_PROBLEMS.unreadable && <StateView state={{ kind: "failed", message: t("changes.unreadable", { branch: data.problem.branch, folder: written(data.problem.folder ?? "") }) }} />}
      {data?.diff != null && (
        <Stack gap="xs" data-testid="shift-changes">
          <Text size="xs" c="dimmed" dir="ltr">
            {t("changes.range", { branch: data.diff.branch, base: data.diff.base.slice(0, 8) })}
          </Text>
          {data.diff.patch === "" ? (
            <Text size="sm" c="dimmed">
              {t("changes.none")}
            </Text>
          ) : (
            <>
              <Code block dir="ltr">
                {data.diff.stat}
              </Code>
              <ScrollArea.Autosize mah={480}>
                <Code block dir="ltr" style={{ whiteSpace: "pre" }}>
                  {data.diff.patch}
                </Code>
              </ScrollArea.Autosize>
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};

/**
 * One shift: its name and state, then the night at a glance (items done, the time it took, who worked
 * it) and its summary (what failed, what waits, what to read first), then one section at a time: its
 * items, moments, decisions, receipts, gates, changes, use of the computer, findings and log. Receipts and logs open filling the screen, a decision as a dialog.
 */
export const ShiftPage = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const { projectId = "", shiftId = "" } = useParams();
  const trail = useProjectTrail(projectId);
  const navigate = useNavigate();
  const { search } = useLocation();
  const floorPath = fillPath(SHIFTS_PAGE_PATHS.floor, { projectId, shiftId });

  useAction(
    () => ({
      descriptor: {
        key: "shift.floor",
        kind: ACTION_KINDS.navigate,
        description: "Show the open shift on the 3D floor, where its night replays from its timeline.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => navigate(floorPath),
    }),
    [floorPath, navigate],
  );
  const shift = useShift(projectId, shiftId);
  const timeline = useTimeline(projectId, shiftId);
  const events = useMemo(() => timeline.data?.events ?? [], [timeline.data]);
  const decisionCounts = timeline.data?.decisions;
  // An agent has the one item its shift gave it, and no list of its own.
  const ofAgent = shift.data !== undefined && shift.data.parentId !== null;
  // An agent works under its shift's settings, and a shift that is over, or goes on in another clone, has no next step here for a change to reach.
  const over = shift.data !== undefined && (isOver(shift.data) || shift.data.elsewhere !== undefined);
  // What a shift uses of the computer is counted for all its agents together, once one has worked.
  const worked = shift.data !== undefined && !ofAgent && !neverWorked(shift.data);
  const computer = useComputerUse(projectId, shiftId, { enabled: worked, live: shift.data?.state === SHIFT_STATES.armed });
  const hasComputer = worked && computer.data !== null;
  const sections = useMemo(
    () => Object.values(SECTIONS).filter((each) => !(ofAgent && each === SECTIONS.items) && !((ofAgent || over) && each === SECTIONS.settings) && (hasComputer || each !== SECTIONS.computer)),
    [ofAgent, over, hasComputer],
  );
  const [section, show] = useViewParam<ShiftSection>(SHIFT_SECTION_PARAM, sections, SETTING_PARAM);
  const [params] = useSearchParams();
  // What is open belongs to the shift it was opened in: another shift starts with nothing open.
  const [opened, setOpened] = useState<{ readonly shiftId: string; readonly receiptId: string | null; readonly log: LogRecord | null }>({ shiftId, receiptId: null, log: null });
  const here = opened.shiftId === shiftId ? opened : { shiftId, receiptId: null, log: null };
  const { opened: openedDecision, openCard, openFull, onOpen: onOpenDecision } = useOpenedDecision(`${projectId}/${shiftId}`);
  const setReceiptId = useCallback((receiptId: string | null) => {
    setOpened({ shiftId, receiptId, log: null });
    onOpenDecision(null);
  }, [shiftId, onOpenDecision]);
  const setLog = useCallback((log: LogRecord | null) => { setOpened({ shiftId, receiptId: null, log }); }, [shiftId]);
  // The review list opened last; null until one is.
  const [listed, setListed] = useState<{ readonly shiftId: string; readonly kind: FindingGroup | null } | null>(null);
  const listedHere = listed?.shiftId === shiftId ? listed : null;
  const listHeading = useRef<HTMLDivElement>(null);
  const receiptIds = shift.data?.receipts.map((receipt) => receipt.id) ?? [];

  useAction(
    () => ({
      descriptor: {
        key: "shift.tab",
        kind: ACTION_KINDS.navigate,
        description: "Show one part of the open shift's page, such as its items, timeline, decisions, receipts, findings or shift log.",
        arguments: {
          type: "object",
          properties: { tab: { type: "string", enum: [...sections], description: "The part to show; log is the shift log." } },
          required: ["tab"],
          additionalProperties: false,
        },
      },
      isAvailable: () => shift.data !== undefined,
      run: (args) => { show(args.tab as ShiftSection); },
    }),
    [shift.data !== undefined, sections, params],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.receipt",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the open shift's receipts: what was done for an item, how it was checked, and what is still open.",
        arguments: {
          type: "object",
          properties: { receiptId: { type: "string", enum: enumOf(receiptIds), description: "The receipt." } },
          required: ["receiptId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => receiptIds.length > 0,
      run: async (args) => {
        const id = String(args.receiptId);
        setReceiptId(id);
        // The agent reads what the person now sees.
        const receipt = await getJson<ReceiptDocument>(fillPath(SHIFT_PATHS.receipt, { projectId, shiftId, receiptId: id }));
        return { id, text: readableMarkdown(receipt.markdown) };
      },
    }),
    [receiptIds.join("|"), projectId, shiftId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.diff",
        kind: ACTION_KINDS.navigate,
        description: `Show what the open shift changed on its branch since it started. The patch comes a part at a time, ${String(AGENT_PATCH_CHARS)} characters unless length says otherwise; read on from the answer's next.`,
        arguments: {
          type: "object",
          properties: {
            from: { type: "number", minimum: 0, description: "Where in the patch to start, in characters; 0 when left out." },
            length: { type: "number", minimum: 1, description: `How many characters of the patch to return; ${String(AGENT_PATCH_CHARS)} when left out.` },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => shift.data !== undefined,
      run: async (args) => {
        show(SECTIONS.changes);
        const read = await getJson<ShiftDiffResponse>(fillPath(SHIFT_PATHS.diff, { projectId, shiftId }));
        if (read.diff === null) return { problem: read.problem };
        const from = optionalWholeNumberArgument(args, "from") ?? 0;
        const length = optionalWholeNumberArgument(args, "length") ?? AGENT_PATCH_CHARS;
        const end = from + length;
        const { patch } = read.diff;
        // The agent reads the patch a part at a time; the person sees all of it on the page.
        return { branch: read.diff.branch, base: read.diff.base, stat: read.diff.stat, patch: patch.slice(from, end), from, next: end < patch.length ? end : null, total: patch.length };
      },
    }),
    [shift.data !== undefined, projectId, shiftId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.computer-use",
        kind: ACTION_KINDS.navigate,
        description: "Show what the open shift uses of the computer: memory and disk in bytes, processor as cores in use, and agents at work, now and at their highest. A figure that could not be read is null.",
        arguments: {
          type: "object",
          properties: { samples: { type: "boolean", description: "Whether to return every figure recorded over the shift too, each with its time in epoch milliseconds; no when left out." } },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => hasComputer,
      run: async (args) => {
        show(SECTIONS.computer);
        const use = await readComputerUse(projectId, shiftId);
        if (use === null) throw new Error("this core does not record what a shift uses of the computer; update Nightshift");
        const { samples, ...figures } = use;
        return args.samples === true ? { ...figures, samples } : figures;
      },
    }),
    [hasComputer, projectId, shiftId],
  );
  // A refresh that is still answering for the shift just left never shows under this shift's address.
  const data = shift.data?.id === shiftId ? shift.data : undefined;
  // The page of one agent tells that agent's moments and time; the timeline it reads is its whole shift's.
  const own = useMemo(() => (data?.parentId === null || data === undefined ? events : momentsOfAgent(events, data)), [events, data]);
  const now = useNow(data?.state === SHIFT_STATES.armed, MINUTE_MS);
  const pace = useMemo(
    () => {
      if (data !== undefined && data.parentId !== null) return paceOfAgent(own, data, now);
      const until = data === undefined ? null : countedTo(data, now);
      return paceOf(events, decisionCounts ?? { parked: 0, answered: 0 }, until);
    },
    [events, own, decisionCounts, data, now],
  );
  const seats = useCastSeats(timeline.data?.seats ?? NO_SEATS);
  const ownModel = data?.models[0];
  // Beside its role and item an agent needs no number to tell it from another of its model.
  const cast = useMemo(() => {
    const told = castOf(events, seats, ownModel);
    return { ...told, figures: told.figures.map((figure) => ({ ...figure, twin: null })) };
  }, [events, seats, ownModel?.host, ownModel?.model]);
  const work = useMemo(() => atWork(data ?? { state: SHIFT_STATES.notArmed }, data?.items ?? [], timeline.data), [data, timeline.data]);
  const decisions = useShiftDecisions(projectId, data, own);
  /** Opens a decision over the page, or where it waits for its answer when it moved to the project. */
  const openOr = (open: OpensDecision): OpensDecision => (decision, answer) => {
    const movedTo = decisions.moved.get(decision.id);
    if (movedTo === undefined) open(decision, answer);
    else void navigate(movedTo);
  };
  const openDecision = openOr(openCard);
  const openDecisionFull = openOr(openFull);
  // An earlier id of a filed shift answers with the one it has now, and the address follows it.
  const movedTo = shift.data !== undefined && !shift.isPlaceholderData && data === undefined ? shift.data.id : null;
  useEffect(() => {
    if (movedTo !== null) void navigate({ pathname: projectShiftPath(projectId, movedTo), search }, { replace: true });
  }, [movedTo, projectId, navigate, search]);
  useNamedRecord((kind, id) => {
    if (data === undefined) return false;
    const receiptId = kind === DESTINATION_KINDS.item ? (data.items.find((item) => item.id === id)?.receiptId ?? null) : id;
    if (kind !== DESTINATION_KINDS.receipt && kind !== DESTINATION_KINDS.item) return false;
    if (!data.receipts.some((receipt) => receipt.id === receiptId)) return false;
    setReceiptId(receiptId);
    return true;
  });
  const sectionLabels: Readonly<Record<ShiftSection, string>> = {
    [SECTIONS.items]: t("sections.items"),
    [SECTIONS.timeline]: t("tabs.timeline"),
    [SECTIONS.decisions]: t("tabs.decisions"),
    [SECTIONS.receipts]: t("sections.receipts"),
    [SECTIONS.gates]: t("sections.gates"),
    [SECTIONS.changes]: t("sections.changes"),
    [SECTIONS.computer]: t("sections.computer"),
    [SECTIONS.findings]: t("sections.snags"),
    [SECTIONS.log]: t("sections.log"),
    [SECTIONS.settings]: t("sections.settings"),
  };
  const fullView = (label: string, open: () => void) => (
    <PageAction label={`${tCommon("record.full")}: ${label}`} icon={<IconArrowsMaximize size={16} />} onClick={open} />
  );

  return (
    <QueryState isPending={shift.isPending || (shift.data !== undefined && data === undefined)} error={shift.error} hasData={data !== undefined} onRetry={() => void shift.refetch()}>
      {data !== undefined && (
        // What is typed or open under one shift never shows under the next.
        <Stack key={data.id} gap="lg" data-testid="shift-page" data-shift={data.id} {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.shift, data.id) }}>
          <PageHeading
            name={data.title}
            trail={trail}
            status={
              <StandingBadge shift={data} />
            }
          />
          <AgentLine projectId={projectId} agent={data} />
          <ShiftMeta shift={data} pace={pace} />
          <FloorButton onClick={() => void navigate(floorPath)} />
          <ShiftHero shift={data} pace={pace} work={work} cast={cast} />
          <div className={layout.split}>
            {/* What holds the shift until the person acts. */}
            <div className={layout.needs}>
              <DamagedShift projectId={projectId} shift={data} />
              <DesertedShift shift={data} />
              {data.watch === SHIFT_WATCH.unwatched && data.gone === undefined && <Unwatched projectId={projectId} shiftId={data.id} />}
              <ElsewhereShift shift={data} />
              <PausedShift projectId={projectId} shift={data} />
              <EvidenceMissing shift={data} />
              <WaitingChanges shift={data} projectId={projectId} />
            </div>
            <Stack gap="lg" className={layout.main}>
              <ViewSwitch label={data.title} value={section} onChange={show} options={sections.map((value) => ({ value, label: sectionLabels[value], icon: SECTION_ICONS[value] }))} />
              {section === SECTIONS.items && <ItemCards projectId={projectId} shift={data} work={work} cast={cast} timeline={timeline.data} pace={pace} onOpen={setReceiptId} />}
              {section === SECTIONS.items && <Competitions projectId={projectId} shift={data} />}
              {section === SECTIONS.timeline && (
                <Stack gap="md">
                  <EvidenceImage src={receiptImageUrl(projectId, shiftId, TIMELINE_IMAGE)} label={t("tabs.timeline")} version={data.state === SHIFT_STATES.armed ? now : undefined} optional />
                  <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
                    <Moments shift={data} events={own} decisions={decisions} empty={t("noMoments")} onOpenDecision={openDecision} />
                  </QueryState>
                </Stack>
              )}
              {section === SECTIONS.decisions && (
                <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
                  <Stack gap="lg">
                    <ShiftDecisionCards projectId={projectId} found={decisions} empty={t("noDecisions")} onOpen={openDecision} onFull={openDecisionFull} />
                    <ShiftNotices projectId={projectId} shift={data} />
                  </Stack>
                </QueryState>
              )}
              {section === SECTIONS.receipts && <ReceiptList shift={data} onOpen={setReceiptId} />}
              {section === SECTIONS.gates && (
                <Section title={t("sections.gates")}>
                  {data.checking && <CheckingLine checking={data.checking} live={data.state === SHIFT_STATES.armed && data.open > 0} />}
                  <GateHistory checks={data.checks} items={data.items} onOpenItem={(item) => { if (item.receiptId !== null) setReceiptId(item.receiptId); }} />
                </Section>
              )}
              {section === SECTIONS.changes && (
                <Section title={t("sections.changes")}>
                  <Changes projectId={projectId} shiftId={shiftId} />
                </Section>
              )}
              {section === SECTIONS.computer && (
                <Section title={t("sections.computer")}>
                  <ComputerUsePanel projectId={projectId} shift={data} query={computer} />
                </Section>
              )}
              {section === SECTIONS.settings && (
                <Section title={t("sections.settings")}>
                  <RuleSettings projectId={projectId} place={{ kind: "shift", shiftId: data.id }} opensAt={params.get(SETTING_PARAM)} />
                </Section>
              )}
              {section === SECTIONS.findings && (
                <Section title={t("sections.snags")}>
                  {data.snags !== null && (
                    <Group gap="xs">
                      <OpenFileLink projectId={projectId} path={data.snags.path} />
                      {fullView(t("sections.snags"), () => { setLog(LOG_RECORDS.snags); })}
                    </Group>
                  )}
                  <Snags projectId={projectId} shift={data} />
                </Section>
              )}
              {section === SECTIONS.log && (
                <Section title={t("sections.log")}>
                  {data.shiftLog !== null && (
                    <Group gap="xs">
                      <OpenFileLink projectId={projectId} path={data.shiftLog.path} />
                      {fullView(t("sections.log"), () => { setLog(LOG_RECORDS.shiftLog); })}
                    </Group>
                  )}
                  <ShiftLogView lines={data.shiftLog?.lines ?? []} />
                </Section>
              )}
            </Stack>
            <aside className={layout.aside}>
              <BroughtBack shift={data} />
              <Deadline shift={data} />
              {/* What a person can say to a running shift stands before what it has done so far; once it is over, what it did comes first. */}
              {!over && <ShiftActions shift={data} projectId={projectId} work={work} />}
              {/* Nothing to review, no review; one whose list was opened stays, so the focus can return to it once its last card is gone. */}
              {(data.review.findings.length > 0 || data.review.first.length > 0 || listedHere !== null) && <ShiftReviewCard projectId={projectId} shift={data} onOpenReceipt={setReceiptId} onList={(kind) => { setListed({ shiftId, kind }); }} />}
              {over && <ShiftActions shift={data} projectId={projectId} work={work} />}
              <CarriedWork projectId={projectId} carried={data.carried} />
              <ArchiveShift projectId={projectId} shift={data} work={work} />
              <PauseHistory history={data.history} />
            </aside>
          </div>
          <FindingsDialog
            shift={data}
            kind={listedHere?.kind ?? null}
            onClose={() => { setListed({ shiftId, kind: null }); }}
            projectId={projectId}
            decisions={decisions}
            onOpenReceipt={setReceiptId}
            onOpenDecision={openDecision}
            onFullDecision={openDecisionFull}
            listHeading={listHeading}
          />
          <ReceiptReader projectId={projectId} shift={data} receiptId={here.receiptId} onOpen={setReceiptId} />
          <LogReader projectId={projectId} shift={data} open={here.log} onOpen={setLog} />
          <DecisionReader decisions={decisions.decisions.filter(({ id }) => !decisions.moved.has(id))} {...openedDecision} onOpen={onOpenDecision} focusInstead={() => listHeading.current} />
        </Stack>
      )}
    </QueryState>
  );
};
