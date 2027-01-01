import { SHIFT_STATES } from "@contracts/shifts";
import type { TimelineSeat } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Box, Divider, Group, Paper, ScrollArea, Stack, Text } from "@mantine/core";
import { useFullscreenElement } from "@mantine/hooks";
import { isNotThere } from "@shared/api/client";
import { useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { projectShiftPath } from "@shared/project-tabs";
import { InPageBar, PageHeading, SecondLink } from "@shared/ui/PageActions";
import { useShiftTrail } from "../shift-trail";
import { freshPage } from "@shared/ui/fresh-page";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { BackArrow } from "@shared/ui/reading-arrows";
import { useLessMotion } from "@shared/settings/use-settings";
import { useShift } from "../api";
import { ShiftGone } from "../ShiftGone";
import { activityOf, recordsOf } from "./activity";
import { ownModelOf } from "../shift-insights";
import { castOf } from "./cast";
import { useCastSeats } from "./characters";
import { FloorDepartures } from "./FloorDepartures";
import { useSceneWords } from "./floor-words";
import { FloorGlance } from "./FloorGlance";
import { FloorMoments } from "./FloorMoments";
import { FloorNow } from "./FloorNow";
import { FloorScenes } from "./FloorScenes";
import type { FloorPick, FloorScene } from "./floor-scene";
import { useAgentName } from "./agent-name";
import { glanceOf } from "./glance";
import { playbackTimes } from "./playback";
import classes from "./floor.module.css";
import { breaksOf, type FloorState, floorAt, spanOf, finishedFloor, withoutCoordinator } from "./replay";
import { countBy } from "./scene/timing";
import { stageAt } from "./stage";
import { FloorControls } from "./FloorControls";
import { FloorPicked } from "./FloorPicked";
import { FloorStatus, PauseNote } from "./FloorStatus";
import { type ShownStory, timesOf, untoldOf } from "./floor-story";
import { useFloorActions } from "./use-floor-actions";
import { useFloorMoments } from "./use-floor-moments";
import { useFloorPalette } from "./use-floor-palette";
import { useFloorPlayback } from "./use-floor-playback";
import { useFloorScene } from "./use-floor-scene";
import { storyOf } from "./story";
import { plainWords } from "@shared/markdown/parse";

const NO_SEATS: readonly TimelineSeat[] = [];

/** A shift on the 3D floor: replayed from its timeline at any moment, or followed live while it runs. */
const Floor = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { projectId = "", shiftId = "" } = useParams();
  const shift = useShift(projectId, shiftId);
  const trail = useShiftTrail(projectId, shift.data?.place);
  const floorDecisions = useProjectQuestions(projectId);
  const palette = useFloorPalette();
  const reducedMotion = useLessMotion();
  const [holder, setHolder] = useState<HTMLDivElement | null>(null);
  const scene = useRef<FloorScene | null>(null);
  const [cinematic, setCinematic] = useState(false);
  const [picked, setPicked] = useState<FloorPick | null>(null);
  const { ref: theatre, toggle: toggleFullScreen, fullscreen } = useFullscreenElement();
  // What a pick opens is drawn outside the scene, so the scene gives the screen back first.
  const pickOnScene = (chosen: FloorPick) => {
    if (fullscreen) void toggleFullScreen();
    setPicked(chosen);
  };
  const { timeline, events } = useFloorMoments(projectId, shiftId);
  const records = recordsOf(timeline.data);
  const history = shift.data?.history;
  const pauses = useMemo(() => breaksOf(history), [history]);
  const story = useMemo(() => storyOf(events, records, pauses), [events, records, pauses]);
  const storyTimes = useMemo(() => story.map((line) => Date.parse(line.at)), [story]);
  const times = useMemo(() => timesOf([...records, ...story]), [records, story]);
  const span = useMemo(() => spanOf(times), [times]);
  const items = shift.data?.items ?? [];
  const itemIds = items.map((item) => item.id);
  const live = shift.data?.state === SHIFT_STATES.armed;
  const order = timeline.data?.after;
  const seats = useCastSeats(timeline.data?.seats ?? NO_SEATS);
  const activity = useMemo(() => activityOf(events, records, seats), [events, records, seats]);
  const beside = useMemo(() => ({ pauses, reviews: activity.reviews }), [pauses, activity]);
  const stops = useMemo(() => [...new Set([...playbackTimes(events), ...timesOf(records), ...timesOf(story.filter(({ kind }) => kind !== "moment"))])].sort((left, right) => left - right), [events, records, story]);
  const playback = useFloorPlayback({ span, times, stops, live, isActing: () => scene.current?.busy === true });
  const { at } = playback;
  const { deserted, finished } = untoldOf(shift.data, at >= (span?.to ?? 0));
  const floorOf = (story: ShownStory): FloorState => {
    const told = floorAt(items, story.events, story.at, order, beside);
    if (story.finished) return finishedFloor(told, items);
    return story.deserted ? withoutCoordinator(told) : told;
  };
  const state = useMemo(() => floorOf({ events, at, deserted, finished }), [items, events, at, order, beside, deserted, finished]);
  const ownModel = shift.data === undefined ? undefined : ownModelOf(shift.data);
  const cast = useMemo(() => castOf(events, seats, ownModel), [events, seats, ownModel?.host, ownModel?.model]);
  const stage = useMemo(() => stageAt(state, cast, at), [state, cast, at]);
  const leads = stage.actors.find(({ coordinates }) => coordinates)?.seat?.deskId;
  const seatedAt = stage.desks.find(({ id }) => id === leads)?.itemId ?? null;
  const words = useSceneWords();
  const noWebgl = useFloorScene(scene, {
    holder,
    ready: shift.data !== undefined,
    palette,
    reducedMotion,
    cinematic,
    cast,
    activity,
    words,
    itemIds,
    times,
    story: { events, at, deserted, finished },
    stage,
    stageOf: (before) => stageAt(floorOf(before), cast, before.at),
    following: playback.following,
    playing: playback.playing,
    speed: playback.speed,
    timing: playback.timing,
    onPick: pickOnScene,
    onManualCamera: () => { setCinematic(false); },
  });
  useFloorActions({
    span,
    story,
    playback,
    stationIds: itemIds,
    decisionIds: glanceOf(state).decisions.map((decision) => decision.decisionId),
    lastAt: (time) => floorAt(items, events, time).last,
    onPick: setPicked,
  });

  const agentName = useAgentName(cast);
  const decisionTitle = (decisionId: string) => floorDecisions.find((decision) => decision.id === decisionId)?.title ?? t("floor.decision");
  const numberOf = (itemId: string | null) => items.find((item) => item.id === itemId)?.number ?? 0;

  if (isNotThere(shift.error)) return <ShiftGone projectId={projectId} shiftId={shiftId} />;
  return (
    <QueryState isPending={shift.isPending || timeline.isPending} error={shift.error ?? timeline.error} hasData={shift.data !== undefined && timeline.data !== undefined} onRetry={() => void Promise.all([shift.refetch(), timeline.refetch()])}>
      {shift.data !== undefined && (
        <Stack gap="sm" className={classes.page}>
          <PageHeading
            name={plainWords(shift.data.title)}
            trail={trail}
            status={<FloorStatus paused={state.paused} pause={state.pause} ended={state.ended} deserted={deserted} finished={finished} />}
          />
          <InPageBar slot="primary">
            <SecondLink label={t("floor.back")} icon={<BackArrow size={16} />} to={projectShiftPath(projectId, shiftId)} />
          </InPageBar>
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
                      <FloorGlance state={state} seatedAt={seatedAt} subagents={playback.liveNow ? (shift.data.subagents ?? 0) : 0} agentOf={(worker) => agentName(worker, at)} decisionTitle={decisionTitle} onPick={setPicked} />
                      <FloorScenes activity={activity} stage={stage} timing={playback.timing} words={words} />
                    </Stack>
                  </ScrollArea.Autosize>
                  <Divider />
                  <Text size="sm" fw={600}>
                    {t("floor.moments")}
                  </Text>
                  <FloorMoments story={story} at={at} numberOf={numberOf} onSeek={playback.seek} />
                </Paper>
              </Group>
              <FloorControls
                span={span}
                playback={playback}
                live={live}
                camera={reducedMotion || noWebgl ? null : { isOn: cinematic, toggle: () => { setCinematic(!cinematic); } }}
                fullScreen={{ filled: fullscreen, toggle: () => void toggleFullScreen() }}
              />
            </Stack>
          )}
          <FloorPicked projectId={projectId} shift={shift.data} timeline={timeline.data} workers={state.workers} decisions={floorDecisions} picked={picked} onPick={setPicked} numberOf={numberOf} />
        </Stack>
      )}
    </QueryState>
  );
};

/** The floor of the shift the address names. The moment it shows and the moments it hears live belong to that shift. */
export const FloorPage = freshPage(Floor);
