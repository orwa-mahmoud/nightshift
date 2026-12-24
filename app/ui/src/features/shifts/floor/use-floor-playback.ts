import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { paceOf, playOn, type Speed } from "./playback";
import type { spanOf } from "./replay";
import { TICK_MS, type Timing, untilNext } from "./scene/timing";

type Span = ReturnType<typeof spanOf>;

interface Playable {
  readonly span: Span;
  /** Every time something is recorded. */
  readonly times: readonly number[];
  /** The times playback stops at. */
  readonly stops: readonly number[];
  /** The shift still runs. */
  readonly live: boolean;
  /** The scene still acts out the moment before. */
  readonly isActing: () => boolean;
}

/** A time kept inside the shift, when its span is known. */
const within = (span: ReturnType<typeof spanOf>, time: number): number => (span === null ? time : Math.min(span.to, Math.max(span.from, time)));

/** Which moment of the shift the floor shows: its newest while followed, the one the person moved to, or each in turn while it plays. */
export const useFloorPlayback = ({ span, times, stops, live, isActing }: Playable) => {
  const [cursor, setCursor] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  /** Whether the newest moment is followed, as the person last chose; a live shift is until they seek. */
  const [followed, setFollowed] = useState<boolean | null>(null);
  const [speed, setSpeed] = useState<Speed>("normal");
  const following = followed ?? live;
  // Following live reads the newest moment in the same render it arrives in, so no update waits.
  const at = (following ? span?.to : cursor) ?? span?.to ?? 0;
  const liveNow = following && live;
  const timing = useMemo((): Timing => {
    if (liveNow) return { kind: "live" };
    const until = untilNext(times, at);
    return playing ? { kind: "plays", at, until, pace: paceOf(stops, at, speed), times } : { kind: "stands", at, until };
  }, [liveNow, playing, at, times, stops, speed]);
  const spanRef = useRef(span);
  spanRef.current = span;
  const acting = useRef(isActing);
  acting.current = isActing;

  useEffect(() => {
    if (!playing || span === null) return undefined;
    const timer = setInterval(() => {
      // The next moment waits until everyone has done what this one asked of them, and somebody is there to see it.
      if (document.hidden || acting.current()) return;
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
    else setPlaying(false);
    setFollowed(!following);
  };
  const seek = useCallback((time: number) => {
    setFollowed(false);
    setCursor(within(spanRef.current, time));
  }, []);
  const pause = () => { setPlaying(false); };
  return { at, following, liveNow, playing, speed, timing, setSpeed, togglePlay, toggleFollowing, seek, pause };
};
