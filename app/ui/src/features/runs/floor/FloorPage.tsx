import { ACCENT } from "@core/theme";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { RUN_STATES } from "@contracts/runs";
import type { TimelineEvent } from "@contracts/timeline";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Box, Button, Drawer, Group, Paper, ScrollArea, SegmentedControl, Slider, Stack, Text, UnstyledButton, useComputedColorScheme, useMantineTheme } from "@mantine/core";
import { useReducedMotion } from "@mantine/hooks";
import { reportError } from "@shared/api/report-error";
import { useAppEvents } from "@shared/api/use-app-events";
import { useAction } from "@shared/catalog/context";
import { decisionKey, useDecisionAnswer } from "@shared/decisions/answer";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenDecisions } from "@shared/decisions/use-open-decisions";
import { useFormat } from "@shared/format";
import { projectRunPath } from "@shared/project-tabs";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";
import { IconArrowLeft } from "@tabler/icons-react";
import { useRun, useTimeline } from "../api";
import { RunActions } from "../run-panels";
import { ReceiptReader } from "../run-records";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import { COORDINATOR, floorAt, spanOf } from "./replay";

/** How much shift time one second of playback covers. */
const SPEEDS = { minute: 60, tenMinutes: 600, hour: 3600 } as const;
type Speed = keyof typeof SPEEDS;
const TICK_MS = 100;
const MS_PER_SECOND = 1000;

/** The floor's colours from the app's theme, so it follows light and dark. */
const usePalette = (): FloorPalette => {
  const theme = useMantineTheme();
  const scheme = useComputedColorScheme("light");
  return useMemo(() => {
    const shade = (color: string, light: number, dark: number) => theme.colors[color]?.[scheme === "dark" ? dark : light] ?? "#888888";
    return {
      ground: scheme === "dark" ? theme.colors.dark[7] : theme.colors.gray[1],
      station: { waiting: shade("gray", 4, 5), working: shade("blue", 5, 6), done: shade("teal", 5, 6), stopped: shade("orange", 5, 6) },
      coordinator: shade(ACCENT, 6, 4),
      helper: shade("cyan", 5, 4),
      paused: scheme === "dark" ? theme.colors.dark[4] : theme.colors.gray[4],
      decision: shade("yellow", 5, 5),
      label: scheme === "dark" ? theme.colors.gray[0] : theme.colors.dark[7],
      grid: scheme === "dark" ? theme.colors.dark[5] : theme.colors.gray[3],
    };
  }, [theme, scheme]);
};

/** Opens a helper's own run, once the helper has one. */
const HelperLink = ({ projectId, helperRunId }: Readonly<{ projectId: string; helperRunId: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  if (helperRunId === undefined) return null;
  return (
    <Anchor component={Link} to={projectRunPath(projectId, helperRunId)}>
      {t("floor.openHelper")}
    </Anchor>
  );
};

/** A shift on the 3D floor: replayed from its timeline at any moment, or followed live while it runs. */
export const FloorPage = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  const { projectId = "", runId = "" } = useParams();
  const trail = useProjectTrail(projectId);
  const navigate = useNavigate();
  const run = useRun(projectId, runId);
  const timeline = useTimeline(projectId, runId);
  const decisions = useOpenDecisions(projectId);
  const palette = usePalette();
  const reducedMotion = useReducedMotion();
  const [holder, setHolder] = useState<HTMLDivElement | null>(null);
  const scene = useRef<FloorScene | null>(null);
  const [noWebgl, setNoWebgl] = useState(false);
  const [extra, setExtra] = useState<readonly TimelineEvent[]>([]);
  const [cursor, setCursor] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  const [following, setFollowing] = useState(false);
  const [speed, setSpeed] = useState<Speed>("tenMinutes");
  const [picked, setPicked] = useState<FloorPick | null>(null);

  const events = useMemo(() => {
    const known = new Set((timeline.data?.events ?? []).map((event) => event.id));
    return [...(timeline.data?.events ?? []), ...extra.filter((event) => !known.has(event.id))];
  }, [timeline.data, extra]);
  const span = spanOf(events);
  const items = run.data?.items ?? [];
  const live = run.data?.state === RUN_STATES.armed;
  const at = cursor ?? span?.to ?? 0;
  const state = useMemo(() => floorAt(items, events, at), [items, events, at]);
  const stateRef = useRef(state);
  stateRef.current = state;

  // New moments of a running shift arrive on the live stream.
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type !== EVENT_TYPES.timeline || event.projectId !== projectId || event.runId !== runId) return;
      setExtra((current) => [...current, event.event]);
    },
    [projectId, runId],
  );
  useAppEvents(onEvent);

  useEffect(() => {
    if (following && span !== null) setCursor(span.to);
  }, [following, span?.to]);

  useEffect(() => {
    if (!playing || span === null) return undefined;
    const timer = setInterval(() => {
      setCursor((current) => {
        const next = (current ?? span.from) + SPEEDS[speed] * TICK_MS;
        if (next >= span.to) {
          setPlaying(false);
          return span.to;
        }
        return next;
      });
    }, TICK_MS);
    return () => { clearInterval(timer); };
  }, [playing, speed, span?.from, span?.to]);

  useEffect(() => {
    const element = holder;
    if (element === null || run.data === undefined) return undefined;
    try {
      const created = new FloorScene(element, palette, reducedMotion, setPicked);
      created.setStations(floorAt(run.data.items, [], 0).stations);
      created.show(stateRef.current);
      scene.current = created;
    } catch (error) {
      reportError(error, "floor:webgl");
      setNoWebgl(true);
      return undefined;
    }
    return () => {
      scene.current?.dispose();
      scene.current = null;
    };
    // The scene is built once per run's set of items; colours and state follow below.
  }, [holder, run.data?.items.map((item) => item.id).join("|"), reducedMotion]);

  useEffect(() => scene.current?.repaint(palette), [palette]);
  useEffect(() => scene.current?.show(state), [state]);

  const togglePlay = () => {
    if (playing) {
      setPlaying(false);
      return;
    }
    setFollowing(false);
    if (span !== null && at >= span.to) setCursor(span.from);
    setPlaying(true);
  };
  const seek = (time: number) => {
    setFollowing(false);
    setCursor(span === null ? time : Math.min(span.to, Math.max(span.from, time)));
  };
  const stationIds = items.map((item) => item.id);
  const decisionIds = state.stations.flatMap((station) => (station.decisionId === null ? [] : [station.decisionId]));
  useDecisionAnswer(decisions);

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
        const moment = events.find((event) => event.id === to);
        const time = Date.parse(moment?.at ?? to);
        if (Number.isNaN(time)) throw new Error(`${to} is neither a time nor a moment of this shift`);
        seek(time);
        return { at: new Date(time).toISOString(), last: floorAt(items, events, time).last };
      },
    }),
    [events.length, span?.from, span?.to],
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
        arguments: { type: "object", properties: { itemId: { type: "string", enum: stationIds.length === 0 ? [""] : stationIds, description: "The item." } }, required: ["itemId"], additionalProperties: false },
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
        arguments: { type: "object", properties: { decisionId: { type: "string", enum: decisionIds.length === 0 ? [""] : decisionIds, description: "The decision." } }, required: ["decisionId"], additionalProperties: false },
      },
      isAvailable: () => decisionIds.length > 0,
      run: (args) => { setPicked({ kind: "decision", decisionId: String(args.decisionId) }); },
    }),
    [decisionIds.join("|")],
  );

  const pickedItem = picked?.kind === "station" ? items.find((item) => item.id === picked.itemId) : undefined;
  const pickedDecision = picked?.kind === "decision" ? (decisions.find((decision) => decision.id === picked.decisionId) ?? null) : null;
  /** The receipt the reader moved to from the picked station's own. */
  const [stepped, setStepped] = useState<{ readonly from: string; readonly to: string } | null>(null);
  const pickedReceipt = pickedItem?.receiptId ?? null;
  const shownReceipt = pickedReceipt !== null && stepped?.from === pickedReceipt ? stepped.to : pickedReceipt;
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
      const decision = decisions.find((candidate) => decisionKey(candidate) === key);
      setPicked(decision === undefined ? null : { kind: "decision", decisionId: decision.id });
    },
    [decisions],
  );
  const pickedWorker = picked?.kind === "worker" ? state.workers.find((worker) => worker.id === picked.workerId) : undefined;
  const helperRun = pickedWorker?.role === "helper" ? run.data?.helpers.find((helper) => helper.itemId === pickedWorker.itemId) : undefined;
  const numberOf = (itemId: string | null) => items.find((item) => item.id === itemId)?.number ?? 0;

  return (
    <QueryState isPending={run.isPending || timeline.isPending} error={run.error ?? timeline.error} hasData={run.data !== undefined && timeline.data !== undefined} onRetry={() => void Promise.all([run.refetch(), timeline.refetch()])}>
      {run.data !== undefined && (
        <Stack gap="sm" h="calc(100vh - 140px)">
          <PageHeading
            name={run.data.title}
            trail={trail}
            status={
              (state.paused || state.ended) && (
                <Group gap="xs">
                  {state.paused && <Badge color="gray">{t("floor.paused")}</Badge>}
                  {state.ended && <Badge color="teal">{t("floor.ended")}</Badge>}
                </Group>
              )
            }
          />
          <PageAction label={t("floor.back")} icon={<IconArrowLeft size={16} />} onClick={() => void navigate(projectRunPath(projectId, runId))} />
          {span === null ? (
            <StateView state={{ kind: "empty", message: t("floor.empty") }} />
          ) : (
            <Group align="stretch" gap="sm" wrap="nowrap" style={{ flex: 1, minHeight: 0 }}>
              <Paper withBorder radius="lg" style={{ flex: 1, minWidth: 0, overflow: "hidden", position: "relative" }}>
                {noWebgl ? <StateView state={{ kind: "failed", message: t("floor.noWebgl") }} /> : <Box ref={setHolder} h="100%" data-testid="floor-canvas" />}
              </Paper>
              <Paper withBorder radius="lg" p="sm" w={280} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <Text size="sm" fw={600}>
                  {t("floor.moments")}
                </Text>
                <ScrollArea style={{ flex: 1 }}>
                  <Stack gap={2}>
                    {events.map((event) => (
                      <UnstyledButton key={event.id} onClick={() => { seek(Date.parse(event.at)); }} data-testid="floor-moment">
                        <Text size="xs" {...(Date.parse(event.at) <= at ? {} : { c: "dimmed" })} fw={state.last?.id === event.id ? 700 : 400}>
                          {format.dateTime(event.at)} · {t(`floor.kinds.${event.kind}`)}
                          {event.itemId === null ? "" : ` · ${t("floor.item", { number: numberOf(event.itemId) })}`}
                        </Text>
                      </UnstyledButton>
                    ))}
                  </Stack>
                </ScrollArea>
              </Paper>
            </Group>
          )}
          {span !== null && (
            <Paper withBorder radius="lg" p="sm">
              <Group gap="sm" wrap="nowrap">
                <Button size="xs" onClick={togglePlay}>
                  {playing ? t("floor.pause") : t("floor.play")}
                </Button>
                {live && (
                  <Button size="xs" variant={following ? "filled" : "light"} onClick={() => { setFollowing((value) => !value); }}>
                    {t("floor.live")}
                  </Button>
                )}
                <Slider
                  style={{ flex: 1 }}
                  min={span.from}
                  max={span.to}
                  step={MS_PER_SECOND}
                  value={at}
                  onChange={seek}
                  label={(value) => format.dateTime(new Date(value).toISOString())}
                  aria-label={t("floor.moments")}
                />
                <Text size="xs" w={150} ta="end">
                  {format.dateTime(new Date(at).toISOString())}
                </Text>
                <SegmentedControl size="xs" aria-label={t("floor.speed")} value={speed} onChange={(value) => { setSpeed(value); }} data={(Object.keys(SPEEDS) as Speed[]).map((value) => ({ value, label: t(`floor.speeds.${value}`) }))} />
              </Group>
            </Paper>
          )}
          <ReceiptReader projectId={projectId} run={run.data} receiptId={shownReceipt} onOpen={openReceipt} />
          <Drawer opened={pickedItem?.receiptId === null} onClose={() => { setPicked(null); }} position="right" title={pickedItem === undefined ? "" : t("floor.item", { number: pickedItem.number })}>
            <Text size="sm">{pickedItem?.title}</Text>
            <Text size="sm" c="dimmed" mt="xs">
              {t("floor.noReceipt")}
            </Text>
          </Drawer>
          <DecisionReader decisions={decisions} openKey={pickedDecision === null ? null : decisionKey(pickedDecision)} onOpen={openDecision} />
          <Drawer
            opened={pickedWorker !== undefined}
            onClose={() => { setPicked(null); }}
            position="right"
            size="lg"
            title={pickedWorker?.id === COORDINATOR ? t("floor.coordinator") : t("floor.helper", { number: numberOf(pickedWorker?.itemId ?? null) })}
          >
            {pickedWorker?.id === COORDINATOR ? <RunActions run={run.data} projectId={projectId} /> : <HelperLink projectId={projectId} helperRunId={helperRun?.id} />}
          </Drawer>
        </Stack>
      )}
    </QueryState>
  );
};
