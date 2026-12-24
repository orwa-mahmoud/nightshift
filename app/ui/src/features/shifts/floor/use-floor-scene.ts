import { reportError } from "@shared/api/report-error";
import { type RefObject, useEffect, useRef, useState } from "react";
import { type FloorActivity, allowanceSizes } from "./activity";
import type { Cast } from "./cast";
import { useFigureName } from "./departures";
import type { ShownStory } from "./floor-story";
import type { useSceneWords } from "./floor-words";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import { type Speed, SPEEDS } from "./playback";
import { countBy, type Timing } from "./scene/timing";
import { type Stage } from "./stage";

/** A step of at most this many moments forward is acted out; a longer jump shows the floor as it stands there. */
const FEW_MOMENTS = 2;

interface Shown {
  /** Where the scene draws; null until the page has it. */
  readonly holder: HTMLElement | null;
  /** The shift has been read. */
  readonly ready: boolean;
  readonly palette: FloorPalette;
  readonly reducedMotion: boolean;
  readonly cinematic: boolean;
  readonly cast: Cast;
  readonly activity: FloorActivity;
  readonly words: ReturnType<typeof useSceneWords>;
  readonly itemIds: readonly string[];
  readonly times: readonly number[];
  readonly story: ShownStory;
  readonly stage: Stage;
  /** The stage of a story, as `stage` is of the one shown now. */
  readonly stageOf: (story: ShownStory) => Stage;
  readonly following: boolean;
  readonly playing: boolean;
  readonly speed: Speed;
  readonly timing: Timing;
  readonly onPick: (pick: FloorPick) => void;
  readonly onManualCamera: () => void;
}

/** Draws the floor in 3D and keeps it at the moment shown; answers whether the browser cannot draw it. */
export const useFloorScene = (scene: RefObject<FloorScene | null>, shown: Shown): boolean => {
  const { holder, ready, palette, reducedMotion, cinematic, cast, activity, words, itemIds, times, story, stage, stageOf, following, playing, speed, timing } = shown;
  const { at } = story;
  const figureName = useFigureName();
  const shownMoments = useRef(0);
  /** Null while the scene shows none. */
  const shownStory = useRef<ShownStory | null>(null);
  const shownCast = useRef<Cast | null>(null);
  const [noWebgl, setNoWebgl] = useState(false);
  const latest = useRef(shown);
  latest.current = shown;

  useEffect(() => {
    const element = holder;
    if (element === null || !ready) return undefined;
    try {
      const created = new FloorScene(element, palette, reducedMotion, (chosen) => { latest.current.onPick(chosen); });
      created.onManualCamera = () => { latest.current.onManualCamera(); };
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
    scene.current.build(latest.current.stage.papers, cast, figureName);
    // A running shift needs a larger room for whoever has just joined it. Everyone moves to their place
    // in it as of a moment ago, and the new moment is acted out from there.
    const before = following ? shownStory.current : null;
    scene.current.show(before === null ? latest.current.stage : stageOf(before), before !== null);
    if (before === null) {
      shownMoments.current = countBy(times, at);
      shownStory.current = story;
    }
    scene.current.setTime(at);
  }, [holder, ready, reducedMotion, palette.labels?.plan, palette.labels?.parking, itemIds.join("|"), cast.figures.map((figure) => `${figure.id}${String(figure.twin)}`).join("|"), JSON.stringify([cast.seating.places, allowanceSizes(activity)])]);

  useEffect(() => {
    scene.current?.direct(cinematic && !reducedMotion);
  }, [cinematic, reducedMotion, holder, cast, palette]);
  useEffect(() => scene.current?.repaint(palette), [palette]);
  useEffect(() => scene.current?.follow(activity, words), [activity, words]);
  useEffect(() => {
    const moments = countBy(times, at);
    const forward = moments - shownMoments.current;
    shownMoments.current = moments;
    shownStory.current = story;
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
  return noWebgl;
};
