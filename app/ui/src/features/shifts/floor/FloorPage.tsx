import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import type { LeaveReason, TimelineEvent, TimelineKind, TimelineSeat } from "@contracts/timeline";
import { LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Badge, Box, Button, Divider, Group, Paper, ScrollArea, SegmentedControl, Slider, Stack, Text, Tooltip, useComputedColorScheme, useMantineTheme } from "@mantine/core";
import { useFullscreenElement, useReducedMotion } from "@mantine/hooks";
import { reportError } from "@shared/api/report-error";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useAction } from "@shared/catalog/context";
import { decisionKey } from "@shared/decisions/answer";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { projectShiftPath } from "@shared/project-tabs";
import { Dialog } from "@shared/ui/Dialog";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";
import { BackArrow } from "@shared/ui/reading-arrows";
import { IconArrowsMaximize, IconArrowsMinimize, IconPlayerPauseFilled, IconPlayerPlayFilled } from "@tabler/icons-react";
import { useShift, useTimeline } from "../api";
import { GONE, STANDING_COLOURS, standingOf } from "@shared/shifts/standing";
import { atWork } from "../at-work";
import { ShiftActions } from "../shift-panels";
import { ReceiptReader } from "../shift-records";
import { activityOf, allowanceSizes, recordsOf } from "./activity";
import { type Cast, castOf } from "./cast";
import { useCastSeats } from "./characters";
import { useFigureName } from "./departures";
import { FloorDepartures } from "./FloorDepartures";
import { useSceneWords } from "./floor-words";
import { FloorGlance, useWorkerName } from "./FloorGlance";
import { FloorMoments } from "./FloorMoments";
import { FloorNow } from "./FloorNow";
import { FloorScenes } from "./FloorScenes";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import { useAgentName } from "./agent-name";
import { glanceOf } from "./glance";
import { paceOf, playbackTimes, playOn, type Speed, SPEEDS } from "./playback";
import classes from "./floor.module.css";
import { breaksOf, COORDINATOR, type FloorState, type FloorWorker, floorAt, spanOf, withLive, finishedFloor, withoutCoordinator, roleKey } from "./replay";
import { countBy, TICK_MS, type Timing, untilNext } from "./scene/timing";
import { stageAt } from "./stage";
import { storyOf } from "./story";
import { MINUTE_MS, SECOND_MS } from "@core/time";
import { enumOf } from "@shared/catalog/arguments";

/** A step of at most this many moments forward is acted out; a longer jump shows the floor as it stands there. */
const FEW_MOMENTS = 2;

/** The floor's colours from the app's theme, so it follows light and dark. */
const usePalette = (): FloorPalette => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const theme = useMantineTheme();
  const scheme = useComputedColorScheme("light");
  return useMemo(() => {
    const shade = (color: string, light: number, dark: number) => theme.colors[color]?.[scheme === "dark" ? dark : light] ?? "#888888";
    return {
      labels: {
        plan: t("floor.planBoard"),
        parking: t("floor.parkingBoard"),
        item: (number) => t("floor.item", { number }),
        role: (role, number) => t(`floor.roles.${roleKey(role, number)}`, { lane: number ?? "" }),
        left: Object.fromEntries(Object.values(LEAVE_REASONS).map((reason) => [reason, t(`floor.left.${reason}`)])) as Record<LeaveReason, string>,
      },
      station: {
        waiting: shade("gray", 4, 5),
        blocked: shade("gray", 6, 7),
        working: shade("blue", 5, 6),
        review: shade("violet", 5, 6),
        done: shade("teal", 5, 6),
        stopped: shade("orange", 5, 6),
      },
      paused: scheme === "dark" ? theme.colors.dark[4] : theme.colors.gray[4],
      decision: shade("yellow", 5, 5),
      failed: shade("red", 6, 5),
    };
  }, [theme, scheme, t]);
};

/** Opens an agent's own page; says so plainly when the records hold none for it. */
const AgentLink = ({ projectId, agentPageId }: Readonly<{ projectId: string; agentPageId: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (agentPageId === undefined) {
    return (
      <Text size="sm" c="dimmed">
        {t("floor.noAgentPage")}
      </Text>
    );
  }
  return (
    <Anchor component={Link} to={projectShiftPath(projectId, agentPageId)}>
      {t("floor.openAgent")}
    </Anchor>
  );
};

/** The agent a figure on the floor stands for: the same role, item and number. */
const agentPageOf = (agents: ShiftDetail["agents"], worker: FloorWorker | undefined) =>
  worker === undefined || worker.role === COORDINATOR ? undefined : agents.find((agent) => agent.role === worker.role && agent.itemId === worker.itemId && agent.number === worker.number);

/** The receipt the reader shows: the one it stepped to from the picked station's own, else that station's. */
const shownReceiptOf = (pickedReceipt: string | null, stepped: { readonly from: string; readonly to: string } | null): string | null => {
  if (pickedReceipt === null) return null;
  return stepped?.from === pickedReceipt ? stepped.to : pickedReceipt;
};

interface FloorStatusProps extends Pick<FloorState, "paused" | "pause" | "ended"> {
  /** The shift runs and its own agent is gone. */
  readonly deserted: boolean;
  /** The shift is over and nobody clocked it out. */
  readonly finished: boolean;
}

/** Whether the shift stands paused or ended at the moment shown; nothing while it is under way. */
const FloorStatus = ({ paused, pause, ended, deserted, finished }: Readonly<FloorStatusProps>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (!paused && pause === null && !ended && !deserted) return null;
  return (
    <Group gap="xs" wrap="nowrap">
      {deserted && <Badge color={STANDING_COLOURS[GONE]}>{t(`state.${GONE}`)}</Badge>}
      {paused && <Badge color="gray">{t("floor.paused")}</Badge>}
      {pause !== null && <Badge color="gray">{t("floor.steps.paused")}</Badge>}
      {ended && pause === null && <Badge color="teal">{t(finished ? `state.${SHIFT_STATES.ended}` : "floor.ended")}</Badge>}
    </Group>
  );
};

/** Why the shift is paused at the moment shown, with what its owner said. */
const PauseNote = ({ pause }: Readonly<Pick<FloorState, "pause">>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (pause === null) return null;
  return (
    <Text size="xs" data-testid="floor-pause">
      <Text span inherit fw={600}>
        {t("floor.steps.paused")}
      </Text>{" "}
      {t(`pause.why.${pause.why}`)}
      {pause.said !== null && pause.said !== "" && ` “${pause.said}”`}
    </Text>
  );
};

const PlayButton = ({ playing, onClick }: Readonly<{ playing: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Button size="xs" radius="xl" leftSection={playing ? <IconPlayerPauseFilled size={14} /> : <IconPlayerPlayFilled size={14} />} onClick={onClick}>
      {playing ? t("floor.pause") : t("floor.play")}
    </Button>
  );
};

/** Fills the screen with the scene and its controls, or gives the lists their place back. */
const FullScreenButton = ({ filled, onClick }: Readonly<{ filled: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const label = filled ? t("floor.exitFullScreen") : t("floor.fullScreen");
  return (
    <Tooltip label={label} withinPortal={false}>
      <ActionIcon variant="light" size={30} aria-label={label} onClick={onClick}>
        {filled ? <IconArrowsMinimize size={16} /> : <IconArrowsMaximize size={16} />}
      </ActionIcon>
    </Tooltip>
  );
};

const NO_SEATS: readonly TimelineSeat[] = [];

/** Moments that give work to somebody. */
const TAKES_WORK: ReadonlySet<TimelineKind> = new Set([TIMELINE_KINDS.itemStarted, TIMELINE_KINDS.agentJoined]);

/** A time kept inside the shift, when its span is known. */
const within = (span: ReturnType<typeof spanOf>, time: number): number => (span === null ? time : Math.min(span.to, Math.max(span.from, time)));

/** Every time something is recorded, once each and in order. */
const timesOf = (events: readonly Pick<TimelineEvent, "at">[]): readonly number[] => [...new Set(events.map((event) => Date.parse(event.at)).filter((time) => !Number.isNaN(time)))].sort((left, right) => left - right);

/** What the scene shows: the moments up to an instant, and what no moment says of the shift by then: that its own agent was gone, or that it was over. */
interface ShownStory {
  readonly events: readonly TimelineEvent[];
  readonly at: number;
  readonly deserted: boolean;
  readonly finished: boolean;
}

/**
 * What no moment says of a shift, so its newest one shows it: nobody writes down that the shift's own agent died, and the
 * app finds it gone; nor that it is over when its last items were closed with no session to clock it out.
 */
const untoldOf = (shift: ShiftDetail | undefined, isNewest: boolean): Pick<ShownStory, "deserted" | "finished"> => {
  if (shift === undefined || !isNewest) return { deserted: false, finished: false };
  return {
    deserted: shift.state === SHIFT_STATES.armed && shift.gone !== undefined,
    finished: shift.state !== SHIFT_STATES.ended && standingOf(shift) === SHIFT_STATES.ended,
  };
};

/** The item picked on the floor that has no receipt to open yet. */
const NoReceiptDialog = ({ item, onClose }: Readonly<{ item: ShiftDetail["items"][number] | undefined; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Dialog opened={item?.receiptId === null} onClose={onClose} title={item === undefined ? "" : t("floor.item", { number: item.number })}>
      <Text size="sm">{item !== undefined && <InlineText text={item.title} />}</Text>
      <Text size="sm" c="dimmed" mt="xs">
        {t("floor.noReceipt")}
      </Text>
    </Dialog>
  );
};

/** One of the floor's switches, filled while it is on. */
const SwitchButton = ({ isOn, onClick, children }: Readonly<{ isOn: boolean; onClick: () => void; children: string }>) => (
  <Button size="xs" variant={isOn ? "filled" : "light"} aria-pressed={isOn} onClick={onClick}>
    {children}
  </Button>
);

/** A shift on the 3D floor: replayed from its timeline at any moment, or followed live while it runs. */
const ShiftFloor = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const timeOf = (instant: number): string => format.dateTime(new Date(instant).toISOString());
  const trail = useProjectTrail(projectId);
  const navigate = useNavigate();
  const shift = useShift(projectId, shiftId);
  const timeline = useTimeline(projectId, shiftId);
  const floorDecisions = useProjectQuestions(projectId);
  const workerName = useWorkerName();
  const figureName = useFigureName();
  const palette = usePalette();
  const reducedMotion = useReducedMotion();
  const [holder, setHolder] = useState<HTMLDivElement | null>(null);
  const scene = useRef<FloorScene | null>(null);
  const shownMoments = useRef(0);
  /** Null while the scene shows none. */
  const shownStory = useRef<ShownStory | null>(null);
  const shownCast = useRef<Cast | null>(null);
  const [noWebgl, setNoWebgl] = useState(false);
  const [extra, setExtra] = useState<readonly TimelineEvent[]>([]);
  const [cursor, setCursor] = useState<number | null>(null);
  const [cinematic, setCinematic] = useState(false);
  const [playing, setPlaying] = useState(false);
  /** Whether the newest moment is followed, as the person last chose; a live shift is until they seek. */
  const [followed, setFollowed] = useState<boolean | null>(null);
  const [speed, setSpeed] = useState<Speed>("normal");
  const [picked, setPicked] = useState<FloorPick | null>(null);
  const { ref: theatre, toggle: toggleFullScreen, fullscreen } = useFullscreenElement();
  const pick = useRef<(pick: FloorPick) => void>(setPicked);
  // What a pick opens is drawn outside the scene, so the scene gives the screen back first.
  pick.current = (chosen) => {
    if (fullscreen) void toggleFullScreen();
    setPicked(chosen);
  };

  const events = useMemo(() => withLive(timeline.data?.events ?? [], extra), [timeline.data, extra]);
  const records = recordsOf(timeline.data);
  const history = shift.data?.history;
  const pauses = useMemo(() => breaksOf(history), [history]);
  const story = useMemo(() => storyOf(events, records, pauses), [events, records, pauses]);
  const storyTimes = useMemo(() => story.map((line) => Date.parse(line.at)), [story]);
  const times = useMemo(() => timesOf([...records, ...story]), [records, story]);
  const span = useMemo(() => spanOf(times), [times]);
  const items = shift.data?.items ?? [];
  const live = shift.data?.state === SHIFT_STATES.armed;
  const following = followed ?? live;
  // Following live reads the newest moment in the same render it arrives in, so no update waits.
  const at = (following ? span?.to : cursor) ?? span?.to ?? 0;
  const order = timeline.data?.after;
  const seats = useCastSeats(timeline.data?.seats ?? NO_SEATS);
  const activity = useMemo(() => activityOf(events, records, seats), [events, records, seats]);
  const beside = useMemo(() => ({ pauses, reviews: activity.reviews }), [pauses, activity]);
  const { deserted, finished } = untoldOf(shift.data, at >= (span?.to ?? 0));
  const floorOf = (story: ShownStory): FloorState => {
    const told = floorAt(items, story.events, story.at, order, beside);
    if (story.finished) return finishedFloor(told, items);
    return story.deserted ? withoutCoordinator(told) : told;
  };
  const state = useMemo(() => floorOf({ events, at, deserted, finished }), [items, events, at, order, beside, deserted, finished]);
  const ownModel = shift.data?.models[0];
  const cast = useMemo(() => castOf(events, seats, ownModel), [events, seats, ownModel?.host, ownModel?.model]);
  const stage = useMemo(() => stageAt(state, cast, at), [state, cast, at]);
  const leads = stage.actors.find(({ coordinates }) => coordinates)?.seat?.deskId;
  const seatedAt = stage.desks.find(({ id }) => id === leads)?.itemId ?? null;
  const stops = useMemo(() => [...new Set([...playbackTimes(events), ...timesOf(records), ...timesOf(story.filter(({ kind }) => kind !== "moment"))])].sort((left, right) => left - right), [events, records, story]);
  const words = useSceneWords();
  const liveNow = following && live;
  const timing = useMemo((): Timing => {
    if (liveNow) return { kind: "live" };
    const until = untilNext(times, at);
    return playing ? { kind: "plays", at, until, pace: paceOf(stops, at, speed), times } : { kind: "stands", at, until };
  }, [liveNow, playing, at, times, stops, speed]);
  const stageRef = useRef(stage);
  stageRef.current = stage;
  const spanRef = useRef(span);
  spanRef.current = span;
  const atRef = useRef(at);
  atRef.current = at;

  // New moments of a running shift arrive on the live stream.
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type !== EVENT_TYPES.timeline || event.projectId !== projectId || event.shiftId !== shiftId) return;
      const add = () => { setExtra((current) => [...current, event.event]); };
      // Who took the work is in the timeline, not in the moment, so the moment waits for it.
      if (TAKES_WORK.has(event.event.kind)) void timeline.refetch().finally(add);
      else add();
    },
    [projectId, shiftId, timeline.refetch],
  );
  useAppEvents(onEvent);
  // Moments sent while the live stream was broken are read again from the timeline, in order, once.
  const refetchTimeline = useCallback(() => void timeline.refetch(), [timeline.refetch]);
  useAppStreamOpened(refetchTimeline);

  useEffect(() => {
    if (!playing || span === null) return undefined;
    const timer = setInterval(() => {
      // The next moment waits until everyone has done what this one asked of them, and somebody is there to see it.
      if (document.hidden || scene.current?.busy === true) return;
      setCursor((current) => {
        const next = playOn(stops, current ?? span.from, TICK_MS, speed);
        if (next >= span.to) {
          setPlaying(false);
          return span.to;
        }
        return next;
      });
    }, TICK_MS);
    return () => { clearInterval(timer); };
  }, [playing, speed, stops, span?.from, span?.to]);

  const ready = shift.data !== undefined;
  useEffect(() => {
    const element = holder;
    if (element === null || !ready) return undefined;
    try {
      const created = new FloorScene(element, palette, reducedMotion, (chosen) => { pick.current(chosen); });
      created.onManualCamera = () => { setCinematic(false); };
      scene.current = created;
      shownStory.current = null;
    } catch (error) {
      reportError(error, "floor:webgl");
      setNoWebgl(true);
      return undefined;
    }
    return () => {
      scene.current?.dispose();
      scene.current = null;
    };
    // Colours, the room and its state follow below.
  }, [holder, ready, reducedMotion, palette.labels?.plan, palette.labels?.parking]);

  useEffect(() => {
    if (scene.current === null) return;
    scene.current.follow(activity, words);
    scene.current.build(stageRef.current.papers, cast, figureName);
    // A running shift needs a larger room for whoever has just joined it. Everyone moves to their place
    // in it as of a moment ago, and the new moment is acted out from there.
    const before = following ? shownStory.current : null;
    scene.current.show(before === null ? stageRef.current : stageAt(floorOf(before), cast, before.at), before !== null);
    if (before === null) {
      shownMoments.current = countBy(times, at);
      shownStory.current = { events, at, deserted, finished };
    }
    scene.current.setTime(at);
  }, [holder, ready, reducedMotion, palette.labels?.plan, palette.labels?.parking, items.map((item) => item.id).join("|"), cast.figures.map((figure) => `${figure.id}${String(figure.twin)}`).join("|"), JSON.stringify([cast.seating.places, allowanceSizes(activity)])]);

  useEffect(() => {
    scene.current?.direct(cinematic && !reducedMotion);
  }, [cinematic, reducedMotion, holder, cast, palette]);
  useEffect(() => scene.current?.repaint(palette), [palette]);
  useEffect(() => scene.current?.follow(activity, words), [activity, words]);
  useEffect(() => {
    const moments = countBy(times, at);
    const forward = moments - shownMoments.current;
    shownMoments.current = moments;
    shownStory.current = { events, at, deserted, finished };
    // The same moment is shown again once more is known of who they are.
    if (forward === 0 && !following && shownCast.current === cast) return;
    shownCast.current = cast;
    scene.current?.show(stage, forward >= 0 && (playing || following || forward <= FEW_MOMENTS));
  }, [stage]);
  useEffect(() => { if (scene.current !== null) scene.current.pace = SPEEDS[speed]; }, [speed, holder, cast]);
  useEffect(() => scene.current?.setTime(at), [at]);
  useEffect(() => {
    if (scene.current !== null) scene.current.timing = timing;
  }, [timing, holder, cast]);

  const togglePlay = () => {
    if (playing) {
      setPlaying(false);
      return;
    }
    setFollowed(false);
    setCursor(at);
    if (span !== null && at >= span.to) setCursor(span.from);
    setPlaying(true);
  };
  const toggleFollowing = () => {
    if (following) setCursor(at);
    setFollowed(!following);
  };
  const seek = useCallback((time: number) => {
    setFollowed(false);
    setCursor(within(spanRef.current, time));
  }, []);
  const stationIds = items.map((item) => item.id);
  const decisionIds = glanceOf(state).decisions.map((decision) => decision.decisionId);

  useAction(
    () => ({
      descriptor: {
        key: "floor.seek",
        kind: ACTION_KINDS.navigate,
        description: "Show the shift on the floor as it stood at one moment: an ISO time, or the id of a moment from the timeline.",
        arguments: { type: "object", properties: { to: { type: "string", description: "An ISO time, or a moment's id." } }, required: ["to"], additionalProperties: false },
      },
      isAvailable: () => span !== null,
      run: (args) => {
        const to = String(args.to);
        const moment = story.find((line) => line.id === to);
        const time = Date.parse(moment?.at ?? to);
        if (Number.isNaN(time)) throw new Error(`${to} is neither a time nor a moment of this shift`);
        seek(time);
        return { at: new Date(time).toISOString(), last: floorAt(items, events, time).last };
      },
    }),
    [story, span?.from, span?.to],
  );
  useAction(
    () => ({
      descriptor: { key: "floor.play", kind: ACTION_KINDS.navigate, description: "Play the shift on the floor from the moment shown.", arguments: { type: "object", properties: {}, required: [], additionalProperties: false } },
      isAvailable: () => span !== null && !playing,
      run: togglePlay,
    }),
    [span?.from, span?.to, playing, at],
  );
  useAction(
    () => ({
      descriptor: { key: "floor.pause", kind: ACTION_KINDS.navigate, description: "Pause the floor's playback.", arguments: { type: "object", properties: {}, required: [], additionalProperties: false } },
      isAvailable: () => playing,
      run: () => { setPlaying(false); },
    }),
    [playing],
  );
  useAction(
    () => ({
      descriptor: {
        key: "floor.station",
        kind: ACTION_KINDS.navigate,
        description: "Open one station of the floor: its item and receipt.",
        arguments: { type: "object", properties: { itemId: { type: "string", enum: enumOf(stationIds), description: "The item." } }, required: ["itemId"], additionalProperties: false },
      },
      isAvailable: () => stationIds.length > 0,
      run: (args) => { setPicked({ kind: "station", itemId: String(args.itemId) }); },
    }),
    [stationIds.join("|")],
  );
  useAction(
    () => ({
      descriptor: {
        key: "floor.decision",
        kind: ACTION_KINDS.navigate,
        description: "Open a decision lit on the floor, to read and answer it.",
        arguments: { type: "object", properties: { decisionId: { type: "string", enum: enumOf(decisionIds), description: "The decision." } }, required: ["decisionId"], additionalProperties: false },
      },
      isAvailable: () => decisionIds.length > 0,
      run: (args) => { setPicked({ kind: "decision", decisionId: String(args.decisionId) }); },
    }),
    [decisionIds.join("|")],
  );

  const pickedItem = picked?.kind === "station" ? items.find((item) => item.id === picked.itemId) : undefined;
  const pickedDecision = picked?.kind === "decision" ? (floorDecisions.find((decision) => decision.id === picked.decisionId) ?? null) : null;
  /** The receipt the reader moved to from the picked station's own. */
  const [stepped, setStepped] = useState<{ readonly from: string; readonly to: string } | null>(null);
  const pickedReceipt = pickedItem?.receiptId ?? null;
  const shownReceipt = shownReceiptOf(pickedReceipt, stepped);
  const openReceipt = useCallback(
    (receiptId: string | null) => {
      if (receiptId === null || pickedReceipt === null) {
        setStepped(null);
        setPicked(null);
      } else setStepped({ from: pickedReceipt, to: receiptId });
    },
    [pickedReceipt],
  );
  const openDecision = useCallback(
    (key: string | null) => {
      const decision = floorDecisions.find((candidate) => decisionKey(candidate) === key);
      setPicked(decision === undefined ? null : { kind: "decision", decisionId: decision.id });
    },
    [floorDecisions],
  );
  const agentName = useAgentName(cast);
  const decisionTitle = (decisionId: string) => floorDecisions.find((decision) => decision.id === decisionId)?.title ?? t("floor.decision");
  const pickedWorker = picked?.kind === "worker" ? state.workers.find((worker) => worker.id === picked.workerId) : undefined;
  const agentPage = agentPageOf(shift.data?.agents ?? [], pickedWorker);
  const numberOf = (itemId: string | null) => items.find((item) => item.id === itemId)?.number ?? 0;

  return (
    <QueryState isPending={shift.isPending || timeline.isPending} error={shift.error ?? timeline.error} hasData={shift.data !== undefined && timeline.data !== undefined} onRetry={() => void Promise.all([shift.refetch(), timeline.refetch()])}>
      {shift.data !== undefined && (
        <Stack gap="sm" className={classes.page}>
          <PageHeading
            name={shift.data.title}
            trail={trail}
            status={<FloorStatus paused={state.paused} pause={state.pause} ended={state.ended} deserted={deserted} finished={finished} />}
          />
          <PageAction label={t("floor.back")} icon={<BackArrow size={16} />} onClick={() => void navigate(projectShiftPath(projectId, shiftId))} />
          {span === null ? (
            <StateView state={{ kind: "empty", message: t("floor.empty") }} />
          ) : (
            <Stack ref={theatre} gap="sm" className={classes.theatre}>
              <Group align="stretch" gap="sm" className={classes.panes}>
                <Paper withBorder radius="lg" className={classes.stage}>
                  {noWebgl ? <StateView state={{ kind: "failed", message: t("floor.noWebgl") }} /> : <Box ref={setHolder} className={classes.scene} role="img" aria-label={t("floor.scene")} data-testid="floor-canvas" />}
                  <FloorNow line={story[countBy(storyTimes, at) - 1] ?? null} numberOf={numberOf} />
                  <FloorDepartures stage={stage} cast={cast} />
                </Paper>
                <Paper withBorder radius="lg" p="sm" className={classes.lists}>
                  <ScrollArea.Autosize mah="50%">
                    <Stack gap="xs">
                      <PauseNote pause={state.pause} />
                      <FloorGlance state={state} seatedAt={seatedAt} subagents={liveNow ? (shift.data.subagents ?? 0) : 0} agentOf={(worker) => agentName(worker, at)} decisionTitle={decisionTitle} onPick={setPicked} />
                      <FloorScenes activity={activity} stage={stage} timing={timing} words={words} />
                    </Stack>
                  </ScrollArea.Autosize>
                  <Divider />
                  <Text size="sm" fw={600}>
                    {t("floor.moments")}
                  </Text>
                  <FloorMoments story={story} at={at} numberOf={numberOf} onSeek={seek} />
                </Paper>
              </Group>
              <Paper withBorder radius="lg" p="sm" className={classes.bar}>
                <Group gap="sm" className={classes.controls}>
                  <PlayButton playing={playing} onClick={togglePlay} />
                  {!reducedMotion && !noWebgl && (
                    <SwitchButton isOn={cinematic} onClick={() => { setCinematic(!cinematic); }}>{t("floor.camera")}</SwitchButton>
                  )}
                  {live && (
                    <SwitchButton isOn={following} onClick={toggleFollowing}>{t("floor.live")}</SwitchButton>
                  )}
                  <Slider
                    className={classes.slider}
                    min={span.from}
                    max={span.to}
                    step={SECOND_MS}
                    largeStep={MINUTE_MS}
                    value={at}
                    onChange={seek}
                    label={timeOf}
                    thumbLabel={t("floor.moments")}
                    thumbValueText={timeOf}
                  />
                  <Text size="xs" className={classes.when}>
                    {timeOf(at)}
                  </Text>
                  <SegmentedControl size="xs" aria-label={t("floor.speed")} value={speed} onChange={(value) => { setSpeed(value); }} data={(Object.keys(SPEEDS) as Speed[]).map((value) => ({ value, label: t(`floor.speeds.${value}`) }))} />
                  {document.fullscreenEnabled && <FullScreenButton filled={fullscreen} onClick={() => void toggleFullScreen()} />}
                </Group>
              </Paper>
            </Stack>
          )}
          <ReceiptReader projectId={projectId} shift={shift.data} receiptId={shownReceipt} onOpen={openReceipt} />
          <NoReceiptDialog item={pickedItem} onClose={() => { setPicked(null); }} />
          <DecisionReader decisions={floorDecisions} openKey={pickedDecision === null ? null : decisionKey(pickedDecision)} onOpen={openDecision} />
          <Dialog
            opened={pickedWorker !== undefined}
            onClose={() => { setPicked(null); }}
            size="lg"
            title={pickedWorker === undefined || pickedWorker.role === COORDINATOR ? workerName({ role: COORDINATOR, number: null }) : t("floor.onItem", { who: workerName(pickedWorker), number: numberOf(pickedWorker.itemId) })}
          >
            {pickedWorker?.id === COORDINATOR ? <ShiftActions shift={shift.data} projectId={projectId} work={atWork(shift.data, items, timeline.data)} /> : <AgentLink projectId={projectId} agentPageId={agentPage?.id} />}
          </Dialog>
        </Stack>
      )}
    </QueryState>
  );
};

/** The floor of the shift its address names. Another shift's floor starts anew, with none of this one's moments. */
export const FloorPage = () => {
  const { projectId = "", shiftId = "" } = useParams();
  return <ShiftFloor key={`${projectId}/${shiftId}`} projectId={projectId} shiftId={shiftId} />;
};
